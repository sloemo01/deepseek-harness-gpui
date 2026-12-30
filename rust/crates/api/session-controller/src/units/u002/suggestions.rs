//! Next-prompt suggestions after a completed turn.
//!
//! When a top-level session's turn ends with `completed`, one auxiliary model
//! request asks for the message the user is most likely to send next. The
//! request reuses the turn's last logged `request/header` (route, adapter
//! defaults and tool definitions) and the session's projected model messages
//! unchanged, then appends a single user instruction. The instruction repeats
//! the person's own newest messages: the app adds context as user messages too,
//! and a small model takes those for theirs. That keeps every byte
//! of the turn's last request as the request prefix, so providers with prompt
//! caching (automatic prefix caching or adapter-placed cache breakpoints)
//! serve the prefix from cache whatever provider the session routes to.
//!
//! Suggestions are process-local UI hints: nothing is appended to the session
//! log, and a suggestion only becomes model-visible when the user sends it as
//! an ordinary, logged user message. Failures are logged at debug level and
//! never affect the turn.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsh_core::events::{EventEnvelope, Message, MessageRole};
use dsh_core_agent::{Agent, AgentLifecycleEdge, CancelCause, CancelSource, LiveAgentRegistry};
use dsh_core_agent_loop::{
    FinishReason, ModelAdapter, ModelMessage, ModelRequest, StepPosition, StreamChunk, TurnSession,
};
use dsh_llm_llm::suggestion::{as_typed, clean};
use dsh_prelude::{futures::StreamExt, serde_json::Value, tokio, tracing};

use super::composer::{AssistantFrameHub, LiveAgentTurnSession};

/// Instruction appended after the cached conversation prefix, followed by what
/// the person typed (see [`instruction`]).
const INSTRUCTION: &str = "[Suggestion mode] Do not continue the task and do not call tools. \
Write the next message this user would type to you, the way it would come from their keyboard.

What it says: work out what they want to get done in this conversation, and write the message that brings them \
closer to it. It can be a short go-ahead, an answer, a correction, the next step or a question they still have. \
If your last reply asked or offered something, write their answer to it. Do not ask about a file, a folder or \
another detail only because your last reply mentions it. Do not ask for something your last reply already \
answers, and do not repeat a message they already sent. It has to be something you can do or answer here.

How it sounds: type the way they do, with the same language, casing, punctuation or lack of it, short forms, \
slang and directness. If they write in capitals, so do you. If they write in lowercase without a full stop, so \
do you. Go by what they typed themselves, not by text they pasted or the app added. Leave out their typos and \
swear words. Make it as long as their messages usually are, but never more than 260 characters, without line breaks.

Never write as the assistant: no offers, no \"Would you like\", \"I can\", \"Let me\" or \"Here is\". For example, \
type \"does it work on windows too?\" and not \"Would you like me to check Windows support?\". No lists and no bold \
text. If nothing fits, reply with nothing. Reply with only the message: no quotes, no preamble, no explanation.";

/// How many of the person's newest messages the instruction repeats, and how
/// much of each. The start shows how someone types; the rest is often pasted.
const TYPED_MESSAGES: usize = 6;
const TYPED_CHARS: usize = 300;

/// Validated suggestion policy. Hosts build it with [`PromptSuggestionConfig::resolve`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptSuggestionConfig {
    /// Whether completed turns request a suggestion at all.
    pub enabled: bool,
    /// Output-token cap for the auxiliary request; reasoning models spend
    /// part of it before the text.
    pub max_output_tokens: u64,
    /// Deadline for the whole auxiliary request.
    pub timeout: Duration,
}

/// Host-supplied overrides; unset fields take the documented defaults.
#[derive(Clone, Debug, Default)]
pub struct PromptSuggestionRequest {
    pub enabled: Option<bool>,
    pub max_output_tokens: Option<u64>,
    pub timeout_ms: Option<u64>,
}

impl PromptSuggestionConfig {
    /// Resolve overrides into a policy: enabled, 1024 output tokens, 30 s.
    ///
    /// @param request host overrides.
    /// @returns the validated policy, or an error naming the invalid field.
    pub fn resolve(request: PromptSuggestionRequest) -> Result<Self, String> {
        let max_output_tokens = request.max_output_tokens.unwrap_or(1024);
        if !(16..=32_768).contains(&max_output_tokens) {
            return Err(format!(
                "prompt suggestion maxOutputTokens must be within 16..=32768, got {max_output_tokens}"
            ));
        }
        let timeout_ms = request.timeout_ms.unwrap_or(30_000);
        if !(1_000..=300_000).contains(&timeout_ms) {
            return Err(format!(
                "prompt suggestion timeoutMs must be within 1000..=300000, got {timeout_ms}"
            ));
        }
        Ok(Self {
            enabled: request.enabled.unwrap_or(true),
            max_output_tokens,
            timeout: Duration::from_millis(timeout_ms),
        })
    }
}

/// One suggestion ready for a session's composer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptSuggestion {
    pub session_id: String,
    /// The completed turn the suggestion follows.
    pub turn: u64,
    pub text: String,
}

/// Receives each ready suggestion; the host forwards it to clients.
pub type PromptSuggestionSink = Arc<dyn Fn(PromptSuggestion) + Send + Sync>;

/// Installs suggestion generation on every live agent of one registry and
/// keeps the latest suggestion per session until the next user message.
pub struct PromptSuggestionBackend {
    model: Arc<dyn ModelAdapter>,
    config: PromptSuggestionConfig,
    sink: PromptSuggestionSink,
    sessions: Mutex<HashMap<String, SessionSlot>>,
}

struct SessionSlot {
    agent: Arc<Agent>,
    observer_id: u64,
    /// Cancels the in-flight request when a newer message supersedes it.
    pending: Option<Arc<CancelSource>>,
    latest: Option<PromptSuggestion>,
}

impl PromptSuggestionBackend {
    /// Install on `registry`. The lifecycle observer holds the backend weakly.
    ///
    /// @param registry live agents to observe.
    /// @param model the same adapter turns use, so every linked provider works.
    /// @param config resolved policy.
    /// @param sink receives each ready suggestion.
    /// @returns the backend; dropping it stops generation.
    pub fn install(
        registry: &LiveAgentRegistry,
        model: Arc<dyn ModelAdapter>,
        config: PromptSuggestionConfig,
        sink: PromptSuggestionSink,
    ) -> Arc<Self> {
        let backend = Arc::new(Self {
            model,
            config,
            sink,
            sessions: Mutex::new(HashMap::new()),
        });
        if !backend.config.enabled {
            return backend;
        }
        let weak = Arc::downgrade(&backend);
        registry.observe_lifecycle(move |agent, edge| {
            let Some(backend) = weak.upgrade() else {
                return;
            };
            match edge {
                AgentLifecycleEdge::Created => backend.attach(agent.clone()),
                AgentLifecycleEdge::Disposed => backend.detach(agent.id().as_str()),
            }
        });
        backend
    }

    /// The latest suggestion for `session_id`, if one is ready and no user
    /// message has been sent since.
    ///
    /// @param session_id the session to read.
    /// @returns the suggestion, or `None`.
    pub fn latest(&self, session_id: &str) -> Option<PromptSuggestion> {
        self.sessions
            .lock()
            .expect("suggestion sessions poisoned")
            .get(session_id)
            .and_then(|slot| slot.latest.clone())
    }

    fn attach(self: &Arc<Self>, agent: Arc<Agent>) {
        if agent.header().origin == Some(dsh_core::session_header::SessionOrigin::Subagent) {
            return;
        }
        let id = agent.id().as_str().to_owned();
        let mut sessions = self.sessions.lock().expect("suggestion sessions poisoned");
        if sessions.contains_key(&id) {
            return;
        }
        let weak = Arc::downgrade(self);
        let observed = id.clone();
        let observer_id = agent.session().observe(Arc::new(move |event| {
            if let Some(backend) = weak.upgrade() {
                backend.handle(&observed, event);
            }
        }));
        sessions.insert(
            id,
            SessionSlot {
                agent,
                observer_id,
                pending: None,
                latest: None,
            },
        );
    }

    fn detach(&self, id: &str) {
        let slot = self
            .sessions
            .lock()
            .expect("suggestion sessions poisoned")
            .remove(id);
        if let Some(mut slot) = slot {
            if let Some(pending) = slot.pending.take() {
                pending.cancel(CancelCause::Hook {
                    reason: "PROMPT_SUGGESTION_DISPOSED".to_owned(),
                });
            }
            slot.agent.session().unobserve(slot.observer_id);
        }
    }

    fn handle(self: &Arc<Self>, id: &str, event: &EventEnvelope) {
        match event.kind.as_str() {
            // Any new input makes the previous suggestion stale.
            "user/message" | "turn/start" => {
                let mut sessions = self.sessions.lock().expect("suggestion sessions poisoned");
                if let Some(slot) = sessions.get_mut(id) {
                    slot.latest = None;
                    if let Some(pending) = slot.pending.take() {
                        pending.cancel(CancelCause::Hook {
                            reason: "PROMPT_SUGGESTION_SUPERSEDED".to_owned(),
                        });
                    }
                }
            }
            "turn/end" => {
                let completed = event
                    .data
                    .get("reason")
                    .and_then(|reason| reason.get("kind"))
                    .and_then(Value::as_str)
                    == Some("completed");
                let Some(turn) = event.data.get("turn").and_then(Value::as_u64) else {
                    return;
                };
                if !completed {
                    return;
                }
                let (source, cancellation) = CancelSource::new();
                let source = Arc::new(source);
                let agent = {
                    let mut sessions =
                        self.sessions.lock().expect("suggestion sessions poisoned");
                    let Some(slot) = sessions.get_mut(id) else {
                        return;
                    };
                    if let Some(previous) = slot.pending.replace(source.clone()) {
                        previous.cancel(CancelCause::Hook {
                            reason: "PROMPT_SUGGESTION_SUPERSEDED".to_owned(),
                        });
                    }
                    slot.agent.clone()
                };
                let backend = self.clone();
                let id = id.to_owned();
                // Observers must not append or block; generation runs on Tokio.
                tokio::spawn(async move {
                    let result = tokio::time::timeout(
                        backend.config.timeout,
                        backend.generate(&agent, cancellation),
                    )
                    .await;
                    let text = match result {
                        Ok(Ok(text)) => text,
                        Ok(Err(error)) => {
                            tracing::debug!(%error, session = %id, "prompt suggestion failed");
                            return;
                        }
                        Err(_) => {
                            source.cancel(CancelCause::Hook {
                                reason: "PROMPT_SUGGESTION_TIMEOUT".to_owned(),
                            });
                            tracing::debug!(session = %id, "prompt suggestion timed out");
                            return;
                        }
                    };
                    backend.publish(&id, turn, &source, text);
                });
            }
            _ => {}
        }
    }

    fn publish(&self, id: &str, turn: u64, source: &Arc<CancelSource>, text: String) {
        let suggestion = {
            let mut sessions = self.sessions.lock().expect("suggestion sessions poisoned");
            let Some(slot) = sessions.get_mut(id) else {
                return;
            };
            // Only the request that is still current may publish.
            if !slot.pending.as_ref().is_some_and(|pending| Arc::ptr_eq(pending, source)) {
                return;
            }
            slot.pending = None;
            if text.is_empty() {
                return;
            }
            let suggestion = PromptSuggestion {
                session_id: id.to_owned(),
                turn,
                text,
            };
            slot.latest = Some(suggestion.clone());
            suggestion
        };
        (self.sink)(suggestion);
    }

    async fn generate(
        &self,
        agent: &Arc<Agent>,
        cancellation: dsh_core_agent::Cancellation,
    ) -> Result<String, String> {
        // The same projection the loop reads, so the prefix matches the
        // turn's last request byte for byte.
        let projection =
            LiveAgentTurnSession::new(agent.clone(), Arc::new(AssistantFrameHub::default()));
        let mut header = projection
            .current_header()
            .await
            .map_err(|failure| failure.to_string())?
            .ok_or_else(|| "session has no request header".to_owned())?;
        let mut messages = projection
            .model_messages()
            .await
            .map_err(|failure| failure.to_string())?;
        if !matches!(
            messages.last().map(|message| message.message.role),
            Some(MessageRole::Assistant)
        ) {
            return Err("the turn did not end on an assistant reply".to_owned());
        }
        let typed = typed(&messages);
        append_instruction(&mut messages, &typed);
        // The output cap is not part of the cached prompt.
        header.config.max_tokens = Some(self.config.max_output_tokens);
        let prepared = self
            .model
            .prepare(&header.config, &cancellation)
            .await
            .map_err(|failure| failure.to_string())?;
        let request = ModelRequest {
            session_id: agent.id(),
            position: StepPosition { turn: 0, step: 0 },
            header,
            messages,
            tool_history: super::tool_history(agent).unwrap_or_default(),
        };
        let mut stream = prepared
            .stream(request, cancellation)
            .map_err(|failure| failure.to_string())?;
        let mut output = String::new();
        let mut finished = false;
        while let Some(chunk) = stream.next().await {
            match chunk.map_err(|failure| failure.to_string())? {
                StreamChunk::TextDelta { text, .. } => output.push_str(&text),
                StreamChunk::ToolCallDelta { .. } => {
                    return Err("the model called a tool instead of suggesting".to_owned());
                }
                StreamChunk::Finish { reason: FinishReason::Stop, .. } => {
                    finished = true;
                    break;
                }
                StreamChunk::Finish { reason, .. } => {
                    return Err(format!("the suggestion ended early: {reason:?}"));
                }
                _ => {}
            }
        }
        if !finished {
            return Err("suggestion stream ended without finish".to_owned());
        }
        Ok(finish(&output, &typed))
    }
}

/// The suggestion to show for `output`, or nothing.
fn finish(output: &str, typed: &[String]) -> String {
    let text = as_typed(clean(output).as_str(), typed);
    // "continue" may come twice; a whole request may not.
    let sent = |line: &String| text.chars().count() > 20 && line.to_lowercase() == text.to_lowercase();
    if typed.iter().any(sent) { String::new() } else { text }
}

/// What the person typed, newest last, one line each. Context the app adds as
/// a user message has another source.
fn typed(messages: &[ModelMessage]) -> Vec<String> {
    let own = |message: &&ModelMessage| {
        message.message.role == MessageRole::User
            && message.message.source.as_ref().is_some_and(|source| source["kind"] == "user")
    };
    let line = |message: &ModelMessage| {
        let parts = message.message.content.as_array().into_iter().flatten();
        let words = parts.filter_map(|part| part["text"].as_str()).flat_map(str::split_whitespace);
        let line = words.collect::<Vec<_>>().join(" ");
        match line.char_indices().nth(TYPED_CHARS) {
            Some((end, _)) => format!("{}…", &line[..end]),
            None => line,
        }
    };
    let mut lines: Vec<String> = messages
        .iter()
        .rev()
        .filter(own)
        .map(line)
        .filter(|line| !line.is_empty())
        .take(TYPED_MESSAGES)
        .collect();
    lines.reverse();
    lines
}

fn instruction(typed: &[String]) -> String {
    if typed.is_empty() {
        return INSTRUCTION.to_owned();
    }
    let lines: String = typed.iter().map(|line| format!("> {line}\n")).collect();
    format!("{INSTRUCTION}\n\nWhat they typed so far, newest last:\n{lines}\nTheir next message:")
}

fn append_instruction(messages: &mut Vec<ModelMessage>, typed: &[String]) {
    messages.push(ModelMessage::from(Message {
        role: MessageRole::User,
        content: dsh_prelude::serde_json::json!([{ "type": "text", "text": instruction(typed) }]),
        id: None,
        source: Some(dsh_prelude::serde_json::json!({ "kind": "prompt-suggestion" })),
        name: None,
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_llm_llm::suggestion::MAX_SUGGESTION_CHARS;

    #[test]
    fn clean_keeps_one_unquoted_line() {
        assert_eq!(clean("\n  \"Run the tests\"\nextra"), "Run the tests");
        assert_eq!(clean("   "), "");
        assert_eq!(clean("a   b\tc"), "a   b\tc");
    }

    #[test]
    fn suggestion_keeps_the_users_voice() {
        for line in [
            "can you check the other one too?",
            "i want the short version",
            "should we keep it?",
            "please do the second one",
            "yep, go ahead",
            "not that one — the other one",
            "why did it say I can run it?",
            "这个也能修吗？",
        ] {
            assert_eq!(clean(line), line);
        }
        for line in [
            "Would you like me to help?",
            "do you want me to retry?",
            "SHALL I run it?",
            "should i take care of it?",
            "I can fix this.",
            "I'll run the tests.",
            "I will take a look.",
            "“Let me fix it.”",
            "Here is the result.",
            "Here’s what I found.",
            "Sure, I'll do it.",
        ] {
            assert_eq!(clean(line), "", "{line}");
        }
    }

    #[test]
    fn a_suggestion_keeps_only_whole_sentences_within_260_characters() {
        let limit = "x".repeat(260);
        let long = "x".repeat(261);
        assert_eq!(clean(&limit), limit);
        assert_eq!(clean(&long), "");
        assert_eq!(clean(&format!("try the other one? {long}")), "try the other one?");
        assert_eq!(clean(&format!("open main.rs from version 4.1 and {long}")), "");
        assert_eq!(clean(&format!("再试一次。{long}")), "再试一次。");
        let unicode = "字🙂".repeat(130);
        assert_eq!(clean(&unicode), unicode);
        assert_eq!(clean(&format!("{unicode}🙂")), "");
        let complete = format!("{}!", "x".repeat(259));
        assert_eq!(clean(&format!("{complete} {long}")), complete);
        assert_eq!(clean("go ahead with that one"), "go ahead with that one");
        assert!(INSTRUCTION.contains(&format!("{MAX_SUGGESTION_CHARS} characters")));
    }

    #[test]
    fn the_instruction_only_appends_to_the_cached_prefix() {
        use dsh_prelude::serde_json::{json, to_vec};
        let mut messages = [
            (MessageRole::System, "System instructions\n"),
            (MessageRole::User, "could you check this?  "),
            (MessageRole::Assistant, "可以。\n"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (role, text))| ModelMessage::from(Message {
            role,
            content: json!([{ "type": "text", "text": text }]),
            id: Some(i.to_string()),
            source: None,
            name: None,
        }))
        .collect::<Vec<_>>();
        let wire = |messages: &[ModelMessage]| {
            to_vec(&messages.iter().map(|row| &row.message).collect::<Vec<_>>()).unwrap()
        };
        let before = wire(&messages);
        append_instruction(&mut messages, &["could you check this?".to_owned()]);
        assert_eq!(messages.len(), 4);
        assert_eq!(wire(&messages[..3]), before);
        let instruction = &messages[3].message;
        assert_eq!(instruction.role, MessageRole::User);
        assert_eq!(instruction.source.as_ref().unwrap()["kind"], "prompt-suggestion");
        let text = instruction.content[0]["text"].as_str().unwrap();
        assert!(text.starts_with(INSTRUCTION));
        assert!(text.ends_with("newest last:\n> could you check this?\n\nTheir next message:"), "{text}");
        assert_eq!(super::instruction(&[]), INSTRUCTION);
    }

    #[test]
    fn only_what_the_person_typed_is_repeated() {
        use dsh_prelude::serde_json::json;
        let row = |role, kind: &str, text: &str| ModelMessage::from(Message {
            role,
            content: json!([{ "type": "text", "text": text }]),
            id: None,
            source: Some(json!({ "kind": kind })),
            name: None,
        });
        let mut messages = vec![
            row(MessageRole::System, "system", "You are an agent."),
            row(MessageRole::User, "user", "WHAT DOES\n  THIS PROJECT DO"),
            row(MessageRole::User, "session-context", "<system-reminder>Current folder: demo</system-reminder>"),
            row(MessageRole::User, "skills", "<system-reminder>Skills</system-reminder>"),
            row(MessageRole::Assistant, "model", "It draws charts. There is a samples folder."),
        ];
        assert_eq!(typed(&messages), ["WHAT DOES THIS PROJECT DO"]);
        messages.push(row(MessageRole::User, "user", "  "));
        messages.push(row(MessageRole::User, "user", &"字".repeat(5_000)));
        let long = typed(&messages);
        assert_eq!(long.len(), 2);
        assert_eq!(long[1].chars().count(), TYPED_CHARS + 1);
        for i in 0..40 {
            messages.push(row(MessageRole::User, "user", &format!("message {i}")));
        }
        let newest = typed(&messages);
        assert_eq!((newest.len(), newest[0].as_str(), newest[5].as_str()), (TYPED_MESSAGES, "message 34", "message 39"));
        assert!(instruction(&vec!["x".repeat(TYPED_CHARS); TYPED_MESSAGES]).len() < 5_000);
    }

    #[test]
    fn a_plain_answer_of_a_small_model_still_reads_like_the_person() {
        let loud = ["WHAT DOES THIS PROJECT DO".to_owned()];
        assert_eq!(finish("Draw a chart from the samples.", &loud), "DRAW A CHART FROM THE SAMPLES");
        assert_eq!(finish("What does this project do", &loud), "", "already sent");
        assert_eq!(finish("Would you like a chart?", &loud), "");
        assert_eq!(finish("continue", &["continue".to_owned()]), "continue");
    }

    #[test]
    fn resolve_applies_defaults_and_rejects_out_of_range_values() {
        let config = PromptSuggestionConfig::resolve(PromptSuggestionRequest::default()).unwrap();
        assert!(config.enabled);
        assert_eq!(config.max_output_tokens, 1024);
        assert_eq!(config.timeout, Duration::from_secs(30));
        assert!(
            PromptSuggestionConfig::resolve(PromptSuggestionRequest {
                max_output_tokens: Some(1),
                ..Default::default()
            })
            .is_err()
        );
    }
}
