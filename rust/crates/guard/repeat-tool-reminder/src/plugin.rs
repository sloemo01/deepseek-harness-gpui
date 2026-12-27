//! Cordis plugin binding for the repeat-tool-call guard.
//!
//! Port of `packages/guard/repeat-tool-reminder/src/index.ts` `apply()`: the row
//! owns configuration only, so the plugin validates it fail-loud, installs one
//! `tools/execute` listener on the live registry, and withdraws the listener
//! when the activation ends.
//!
//! Native seams. The oracle's `tools/post-execute` listener is expressed with
//! the pipeline's own context channel: the wrapper counts the attempt, awaits
//! the delegated dispatch, then defers the reminder onto the execution, so the
//! reminder rides the settled result exactly as `additionalContexts` rides both
//! oracle decision variants. Its `agent/pre-step` reset hook is expressed as a
//! session-log read: repetition across a user interjection is not a loop, and
//! the newest `user/message` with source kind `user` is the interjection.
//!
//! A call denied before dispatch never reaches the execute waterfall, so a
//! denied repeat does not advance the chain (the oracle counts it in
//! post-execute). `run_code`-style nested executions are transparent in both.

use std::sync::Arc;

use dsh_core_agent::Agent;
use dsh_core_session::units::u023b::UserMessage;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::{
    BoxFuture, ContentBlock, ExecuteListener, ExecuteOutput, Next, ToolRunContext,
    WaterfallListener,
};
use dsh_cordis::{Context, Plugin};
use dsh_llm_llm::units::u085b::MessageSource;
use dsh_prelude::anyhow::{self, anyhow};
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::uuid::Uuid;
use dsh_prelude::{async_trait, tracing};

use crate::units::u040a::{
    Config, ConfigError, ContentPart, Guard, ToolExecution, UserMessage as GuardReminder,
};

/// The one service the row injects, matching the oracle's `tools` dependency.
pub const TOOLS_SERVICE: &str = "tools";

/// Plugin name, matching the oracle's `name` export.
pub const PLUGIN_NAME: &str = crate::units::u040a::NAME;

/// Per-agent chain identity: the agent's scope, the native stand-in for the
/// oracle's `WeakMap<Agent, Chain>` key.
pub type AgentKey = u64;

/// The installed guard: validated configuration plus one registry listener.
pub struct RepeatToolReminderPlugin {
    guard: Arc<Guard<AgentKey>>,
}

impl RepeatToolReminderPlugin {
    /// Validate `config` per the fail-loud contract, exactly as the oracle does
    /// at load time.
    ///
    /// # Errors
    /// Returns the oracle's own message for an empty, duplicated, non-integer,
    /// or sub-2 `thresholds` list and for a non-positive
    /// `argumentsPreviewChars`.
    pub fn new(config: &Config) -> Result<Self, ConfigError> {
        Ok(Self {
            guard: Arc::new(Guard::new(config)?),
        })
    }

    /// Parse the row's config payload and install the guard.
    ///
    /// # Errors
    /// Fails when the payload does not decode as [`Config`] or fails
    /// [`Self::new`]'s validation.
    pub fn from_value(config: &Value) -> anyhow::Result<Self> {
        let config: Config = serde_json::from_value(config.clone())
            .map_err(|error| anyhow!("{PLUGIN_NAME}: invalid config: {error}"))?;
        Ok(Self::new(&config)?)
    }

    /// The guard this plugin installed, for callers that read chain state.
    pub fn guard(&self) -> &Arc<Guard<AgentKey>> {
        &self.guard
    }
}

#[async_trait]
impl Plugin for RepeatToolReminderPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        let registry = ctx
            .get::<ToolRegistry>(TOOLS_SERVICE)
            .ok_or_else(|| anyhow!("{PLUGIN_NAME} requires injected service {TOOLS_SERVICE}"))?;
        let listener: Arc<ExecuteListener> = Arc::new(ReminderListener {
            guard: self.guard.clone(),
        });
        registry.add_execute_listener(listener.clone());
        ctx.effect(move || async move {
            registry.remove_execute_listener(&listener);
        })?;
        Ok(())
    }
}

/// One model-direct attempt in the guard's own vocabulary.
fn attempted(exec: &ToolRunContext) -> ToolExecution<AgentKey> {
    ToolExecution {
        agent: exec.agent.as_deref().map(|agent| agent.scope_key().id()),
        parent: exec.parent.map(|_| 0),
        name: exec.name.clone(),
        arguments: exec.arguments.clone(),
    }
}

/// Sequence of the newest logged user interjection, or `None` when the caller
/// cannot observe one. Only source kind `user` counts: contexts this guard (or
/// any other plugin) injected are not interjections.
fn latest_user_message(agent: &Agent) -> Option<u64> {
    agent
        .events()
        .iter()
        .rev()
        .find(|event| {
            event.kind == "user/message"
                && event
                    .data
                    .get("source")
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str)
                    == Some("user")
        })
        .map(|event| event.seq.get())
}

/// The guard's reminder in the canonical session vocabulary.
fn reminder_message(reminder: &GuardReminder) -> Option<UserMessage> {
    let text = reminder
        .content
        .iter()
        .map(|part| match part {
            ContentPart::Text { text } => text.as_str(),
        })
        .collect::<String>();
    let source = MessageSource::Other(json!({
        "kind": reminder.source.kind,
        "form": reminder.source.form,
        "summary": reminder.source.summary,
    }));
    Some(UserMessage::new(
        Uuid::new_v4().to_string(),
        vec![ContentBlock::text_block(text)],
        source,
    ))
}

struct ReminderListener {
    guard: Arc<Guard<AgentKey>>,
}

impl WaterfallListener<ToolRunContext, ExecuteOutput> for ReminderListener {
    fn call<'a>(
        &'a self,
        exec: &'a ToolRunContext,
        next: Next<'a, ExecuteOutput>,
    ) -> BoxFuture<'a, ExecuteOutput> {
        Box::pin(async move {
            // Count first: the chain advances regardless of the delegated
            // outcome, so a failing repeat still trips the next threshold.
            let interjection = exec.agent.as_deref().and_then(latest_user_message);
            let reminder = self.guard.observe_after(&attempted(exec), interjection);
            let outcome = next.run().await;
            if let Some(reminder) = reminder {
                match reminder_message(&reminder) {
                    Some(message) => exec.defer_context(message),
                    None => tracing::warn!("{PLUGIN_NAME}: reminder had no text part"),
                }
            }
            outcome
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::{SESSION_FORMAT_VERSION, SessionHeader, SessionId as CoreSessionId};
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_core_tools::units::u022b::{
        DefineToolOptions, ToolDefinition, ToolExecutionInput, ToolExecutionResult, ToolSignal,
        define_tool,
    };
    use dsh_cordis::Runtime;
    use dsh_prelude::tokio;

    const GENTLE: &str = "You are repeating the exact same tool call with identical arguments. \
Carefully analyze the previous result before calling again: if the task is \
not complete, try a different approach or different arguments instead of \
repeating the call.";

    struct ToolsProvider {
        registry: Arc<ToolRegistry>,
    }

    #[async_trait]
    impl Plugin for ToolsProvider {
        fn name(&self) -> &'static str {
            "tools-provider"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide(TOOLS_SERVICE, self.registry.clone())?;
            Ok(())
        }
    }

    fn agent(id: &str) -> Arc<Agent> {
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: CoreSessionId::from(id),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        Agent::compose(
            LiveSession::new(header, vec![]).unwrap(),
            AgentOptions::default(),
        )
        .unwrap()
    }

    fn tool(name: &str) -> Arc<ToolDefinition> {
        Arc::new(
            define_tool(DefineToolOptions {
                name: name.into(),
                description: name.into(),
                parameters: json!({}),
                output_schema: json!({"type": "object", "additionalProperties": true}),
                render: Arc::new(|_, _| Ok(vec![ContentBlock::text_block("ok")])),
                presentation_meta: None,
                defer_loading: None,
                timeout_ms: None,
                is_concurrency_safe: None,
                execute: Arc::new(|args: Value, _exec| Box::pin(async move { Ok(args) })),
                project_content: None,
                finalize_content: None,
                present_call: None,
                present_result: None,
            })
            .expect("valid tool definition"),
        )
    }

    struct Harness {
        runtime: Option<Runtime>,
        registry: Arc<ToolRegistry>,
        agent: Arc<Agent>,
        _registrations: Vec<dsh_core_tools::units::u022a::ToolRegistration>,
    }

    async fn harness(config: &Config) -> Harness {
        let registry = Arc::new(ToolRegistry::new());
        let agent = agent("repeat-session");
        let mut registrations = Vec::new();
        for name in ["read", "other"] {
            registrations.push(registry.register(tool(name)).expect("registered"));
        }
        let mut runtime = Runtime::new();
        runtime
            .mount(&ToolsProvider {
                registry: registry.clone(),
            })
            .await
            .expect("tools service");
        runtime
            .mount(&RepeatToolReminderPlugin::new(config).expect("valid config"))
            .await
            .expect("mounted");
        Harness {
            runtime: Some(runtime),
            registry,
            agent,
            _registrations: registrations,
        }
    }

    impl Harness {
        async fn shutdown(&mut self) {
            if let Some(runtime) = self.runtime.take() {
                runtime.shutdown().await;
            }
        }

        async fn call(&self, name: &str, arguments: Value) -> ToolExecutionResult {
            self.call_with(name, arguments, None).await
        }

        async fn call_with(
            &self,
            name: &str,
            arguments: Value,
            parent: Option<u64>,
        ) -> ToolExecutionResult {
            let mut input =
                ToolExecutionInput::root("call-1", name, arguments, ToolSignal::new());
            input.agent = Some(self.agent.clone());
            input.tool_set = Some(self.registry.resolve_for_agent(&self.agent));
            input.parent = parent;
            self.registry.execute_input(input).await
        }
    }

    fn notices(result: &ToolExecutionResult) -> Vec<(String, String, Option<String>)> {
        result
            .additional_contexts
            .iter()
            .filter_map(|message| match message.message() {
                dsh_llm_llm::units::u085b::Message::User { content, source, .. } => {
                    let text = content
                        .iter()
                        .filter_map(ContentBlock::text)
                        .collect::<Vec<_>>()
                        .join("");
                    let source = serde_json::to_value(source).ok()?;
                    Some((
                        text,
                        source.get("kind")?.as_str()?.to_owned(),
                        source
                            .get("summary")
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                    ))
                }
                _ => None,
            })
            .collect()
    }

    #[dsh_prelude::tokio::test]
    async fn third_identical_call_defers_the_gentle_reminder_and_the_fifth_the_detailed_one() {
        let mut harness = harness(&Config::default()).await;
        let call = || harness.call("read", json!({"path": "/tmp/x"}));
        let first = call().await;
        assert!(!first.is_error);
        assert!(notices(&first).is_empty());
        assert!(notices(&call().await).is_empty());
        let third = notices(&call().await);
        assert_eq!(third.len(), 1);
        assert_eq!(third[0].0, GENTLE);
        assert_eq!(third[0].1, "repeat-tool-reminder");
        assert_eq!(third[0].2.as_deref(), Some("read × 3"));
        assert!(notices(&call().await).is_empty());
        let fifth = notices(&call().await);
        assert_eq!(fifth.len(), 1);
        assert!(fifth[0].0.starts_with("Repeated tool call detected:"));
        assert!(fifth[0].0.contains("- tool: read\n"));
        assert!(fifth[0].0.contains("- consecutive_calls: 5\n"));
        assert!(fifth[0].0.contains(r#"- arguments: {"path":"/tmp/x"}"#));
        assert_eq!(fifth[0].2.as_deref(), Some("read × 5"));
        harness.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn a_different_tracked_call_resets_the_run() {
        let mut harness = harness(&Config::default()).await;
        harness.call("read", json!({"q": 1})).await;
        harness.call("read", json!({"q": 1})).await;
        harness.call("other", json!({})).await;
        harness.call("read", json!({"q": 1})).await;
        harness.call("read", json!({"q": 1})).await;
        let third = notices(&harness.call("read", json!({"q": 1})).await);
        assert_eq!(third.len(), 1);
        assert_eq!(third[0].0, GENTLE);
        harness.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn excluded_calls_are_transparent_and_property_order_is_ignored() {
        let config = Config {
            exclude: vec!["other".into()],
            ..Default::default()
        };
        let mut harness = harness(&config).await;
        harness.call("read", json!({"a": 1, "b": {"y": 2, "x": 3}})).await;
        harness.call("other", json!({})).await;
        harness.call("read", json!({"b": {"x": 3, "y": 2}, "a": 1})).await;
        harness.call("other", json!({})).await;
        let third = notices(&harness.call("read", json!({"a": 1, "b": {"x": 3, "y": 2}})).await);
        assert_eq!(third.len(), 1, "excluded calls neither count nor reset");
        harness.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn nested_calls_neither_count_nor_reset() {
        let mut harness = harness(&Config::default()).await;
        harness.call("read", json!({})).await;
        // A nested execution of the same tracked call is transparent.
        let nested = harness
            .call_with("read", json!({}), Some(7))
            .await;
        assert!(notices(&nested).is_empty());
        harness.call("read", json!({})).await;
        let third = notices(&harness.call("read", json!({})).await);
        assert_eq!(third.len(), 1);
        assert_eq!(third[0].2.as_deref(), Some("read × 3"));
        harness.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn a_user_interjection_restarts_the_chain() {
        let mut harness = harness(&Config::default()).await;
        harness.call("read", json!({})).await;
        harness.call("read", json!({})).await;
        harness
            .agent
            .append_surface_event(
                "user/message",
                json!({
                    "id": Uuid::new_v4().to_string(),
                    "role": "user",
                    "content": [{"type": "text", "text": "stop repeating"}],
                    "source": {"kind": "user"},
                }),
                json!("append"),
                None,
            )
            .expect("appended interjection");
        harness.call("read", json!({})).await;
        assert!(notices(&harness.call("read", json!({})).await).is_empty());
        let third = notices(&harness.call("read", json!({})).await);
        assert_eq!(third.len(), 1, "the run restarted at the interjection");
        assert_eq!(third[0].2.as_deref(), Some("read × 3"));
        harness.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn disposal_withdraws_the_listener() {
        let mut harness = harness(&Config::default()).await;
        harness.shutdown().await;
        for _ in 0..3 {
            assert!(
                notices(&harness.call("read", json!({})).await).is_empty(),
                "a disposed guard counts nothing"
            );
        }
    }

    #[test]
    fn invalid_configuration_fails_loud_with_the_oracle_message() {
        let empty = Config {
            thresholds: vec![],
            ..Default::default()
        };
        assert_eq!(
            RepeatToolReminderPlugin::new(&empty).err().unwrap().0,
            "repeat-tool-reminder: `thresholds` must not be empty"
        );
        let low = Config {
            thresholds: vec![1.0],
            ..Default::default()
        };
        assert_eq!(
            RepeatToolReminderPlugin::new(&low).err().unwrap().0,
            "repeat-tool-reminder: invalid threshold 1 — every threshold must be an integer >= 2"
        );
        let preview = Config {
            arguments_preview_chars: 0.0,
            ..Default::default()
        };
        assert_eq!(
            RepeatToolReminderPlugin::new(&preview).err().unwrap().0,
            "repeat-tool-reminder: invalid argumentsPreviewChars 0 — must be an integer >= 1"
        );
    }

    #[test]
    fn config_decodes_the_oracle_key_names() {
        let plugin = RepeatToolReminderPlugin::from_value(&json!({
            "thresholds": [4, 2],
            "include": ["mcp_*"],
            "exclude": ["mcp_safe"],
            "argumentsPreviewChars": 24,
        }))
        .expect("decodes");
        let guard = plugin.guard();
        assert!(guard.tracked("mcp_read"));
        assert!(!guard.tracked("mcp_safe"));
        assert!(!guard.tracked("read"));
        // Sorted ascending, so 2 is the gentle tier even though it was listed second.
        let exec = |_| ToolExecution::<AgentKey> {
            agent: Some(1),
            parent: None,
            name: "mcp_read".into(),
            arguments: json!({}),
        };
        assert!(guard.observe(&exec(())).is_none());
        let second = guard.observe(&exec(())).expect("threshold 2");
        let ContentPart::Text { text } = &second.content[0];
        assert_eq!(text, GENTLE);
    }
}
