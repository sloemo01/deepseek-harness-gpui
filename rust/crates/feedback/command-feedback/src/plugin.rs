//! Cordis face of `@deepseek-ai/dsh-command-feedback`.
//!
//! The oracle plugin mounts one service (`sessionFeedback`, the Host Remote a
//! product surface records through) and one global command (`/feedback`).
//! Recording appends one authoritative log-only `feedback/record` event and
//! starts no model work, so acknowledging means "logged", not "durable".

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput, SessionStore};
use dsh_core_session::SessionId;
use dsh_identity_anonymous_user_id::units::u010c::get_or_create_anonymous_user_id;
use dsh_interaction_commands::units::u007c::{
    CommandDefinition, CommandDefinitionId, CommandHandler, CommandInputDescriptor,
    CommandInvocation, CommandResult, CommandRuntime,
};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::{self, Value},
};

use crate::units::u004c::{
    FeedbackRecord, SessionFeedbackFailure, SessionFeedbackRecordRequest,
    SessionFeedbackRecordResult, SessionFeedbackRecorded, execute_feedback_command,
    feedback_event_payload,
};

/// Cordis service key published by the oracle service class.
pub const SESSION_FEEDBACK_SERVICE_KEY: &str = "sessionFeedback";
/// Plugin name used in activation diagnostics.
pub const PLUGIN_NAME: &str = "command-feedback";
/// Branded identity the oracle registers the command under.
pub const FEEDBACK_COMMAND_DEFINITION_ID: &str = "@deepseek-ai/dsh-command-feedback";
/// Command name as typed by a human.
pub const FEEDBACK_COMMAND_NAME: &str = "feedback";
/// Command description shown by command surfaces.
pub const FEEDBACK_COMMAND_DESCRIPTION: &str = "Record feedback about this session";
/// Input hint; the command takes free-form text.
pub const FEEDBACK_COMMAND_HINT: &str = "<text>";
/// Session event type the row appends.
pub const FEEDBACK_EVENT_TYPE: &str = "feedback/record";
/// Live Session store the row resolves ids against.
pub const SESSIONS_SERVICE_KEY: &str = "sessions";
/// Command registry the row registers into.
pub const COMMANDS_SERVICE_KEY: &str = "commands";

/// Append one `feedback/record` event to a live Session.
///
/// Surrounding whitespace is discarded and a blank text is recorded as absent;
/// an entry with neither text nor category is still recorded.
pub fn record_feedback(session: &LiveSession, entry: &FeedbackRecord) -> Result<()> {
    let data = serde_json::to_value(feedback_event_payload(entry))?;
    session.append(SessionEventInput {
        kind: FEEDBACK_EVENT_TYPE.to_owned(),
        data,
        surface_op: None,
        source_event_seqs: None,
        ignorable: None,
        time: None,
    })?;
    Ok(())
}

/// Render one `sessionFeedback.record` outcome as the Remote envelope
/// (`{ok: true, value}` / `{ok: false, error}`).
pub fn record_response(result: &SessionFeedbackRecordResult) -> Value {
    match result {
        Ok(recorded) => serde_json::json!({ "ok": true, "value": recorded }),
        Err(failure) => serde_json::json!({ "ok": false, "error": failure }),
    }
}

/// The `sessionFeedback` Host Remote service.
pub struct SessionFeedbackService {
    sessions: Arc<SessionStore>,
}

impl SessionFeedbackService {
    pub fn new(sessions: Arc<SessionStore>) -> Self {
        Self { sessions }
    }

    /// Record one remark on a live Session, or report that no live Session
    /// carries the id. A failed log append propagates as an error, exactly like
    /// the oracle's synchronous `session.append`.
    pub fn record(
        &self,
        request: &SessionFeedbackRecordRequest,
    ) -> Result<SessionFeedbackRecordResult> {
        let Some(session) = self.sessions.get(&SessionId::from(request.session_id.as_str())) else {
            return Ok(Err(SessionFeedbackFailure::SessionNotFound {
                session_id: request.session_id.clone(),
            }));
        };
        record_feedback(
            &session,
            &FeedbackRecord {
                text: request.text.clone(),
                category: request.category,
            },
        )?;
        Ok(Ok(SessionFeedbackRecorded { recorded: true }))
    }
}

/// Reads the harness-wide anonymous user id acknowledged by `/feedback`.
pub type AnonymousUserIdSource = Arc<dyn Fn() -> String + Send + Sync>;

/// Mounts `sessionFeedback` and the global `/feedback` command.
pub struct CommandFeedbackPlugin {
    anonymous_user: AnonymousUserIdSource,
}

impl Default for CommandFeedbackPlugin {
    fn default() -> Self {
        Self::new(Arc::new(|| get_or_create_anonymous_user_id().as_str().to_owned()))
    }
}

impl CommandFeedbackPlugin {
    pub fn new(anonymous_user: AnonymousUserIdSource) -> Self {
        Self { anonymous_user }
    }
}

#[async_trait]
impl Plugin for CommandFeedbackPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let sessions = ctx
            .get::<SessionStore>(SESSIONS_SERVICE_KEY)
            .ok_or_else(|| anyhow!("command-feedback requires the `sessions` service"))?;
        let commands = ctx
            .get::<CommandRuntime>(COMMANDS_SERVICE_KEY)
            .ok_or_else(|| anyhow!("command-feedback requires the `commands` service"))?;
        ctx.provide(
            SESSION_FEEDBACK_SERVICE_KEY,
            Arc::new(SessionFeedbackService::new(sessions.clone())),
        )?;
        let registration = commands
            .register(
                CommandDefinition {
                    definition_id: Some(CommandDefinitionId::new(FEEDBACK_COMMAND_DEFINITION_ID)),
                    name: FEEDBACK_COMMAND_NAME.to_owned(),
                    description: FEEDBACK_COMMAND_DESCRIPTION.to_owned(),
                    input: Some(CommandInputDescriptor {
                        hint: FEEDBACK_COMMAND_HINT.to_owned(),
                        attachments: None,
                    }),
                    record_input: Some(false),
                    handler: Arc::new(FeedbackCommand {
                        sessions,
                        anonymous_user: self.anonymous_user.clone(),
                    }),
                },
                None,
            )
            .map_err(|error| anyhow!("{error}"))?;
        ctx.effect(move || async move { drop(registration); })?;
        Ok(())
    }
}

struct FeedbackCommand {
    sessions: Arc<SessionStore>,
    anonymous_user: AnonymousUserIdSource,
}

#[async_trait]
impl CommandHandler for FeedbackCommand {
    async fn invoke(
        &self,
        invocation: CommandInvocation,
    ) -> Result<CommandResult, Box<dyn std::error::Error + Send + Sync>> {
        let session_id = invocation.agent.scope_key();
        let session_id = session_id.as_str();
        match execute_feedback_command(&invocation.raw_input, session_id, &(self.anonymous_user)()) {
            crate::units::u004c::FeedbackCommandResult::Error { text } => {
                Ok(CommandResult::Error { text })
            }
            crate::units::u004c::FeedbackCommandResult::Success { text, event } => {
                let session = self
                    .sessions
                    .get(&SessionId::from(session_id))
                    .ok_or_else(|| anyhow!("session {session_id} is not live"))?;
                record_feedback(&session, &event)?;
                Ok(CommandResult::Success {
                    text: Some(text),
                    source_event_seq: None,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core_session::{EventEnvelope, SESSION_FORMAT_VERSION, SessionHeader, SessionSeq};
    use dsh_interaction_commands::units::u007c::{CommandAgent, CommandSessionLog, ScopeKey};
    use dsh_prelude::serde_json::json;

    struct Log;

    impl CommandSessionLog for Log {
        fn append_command_run(
            &self,
            _: dsh_interaction_commands::units::u007c::CommandRunEvent,
        ) -> std::result::Result<(), dsh_interaction_commands::units::u007c::CommandLogError> {
            Ok(())
        }
        fn append_command_done(
            &self,
            _: dsh_interaction_commands::units::u007c::CommandDoneEvent,
        ) -> std::result::Result<(), dsh_interaction_commands::units::u007c::CommandLogError> {
            Ok(())
        }
    }

    struct Agent(ScopeKey);

    impl CommandAgent for Agent {
        fn scope_key(&self) -> ScopeKey {
            self.0.clone()
        }
        fn session_log(&self) -> Arc<dyn CommandSessionLog> {
            Arc::new(Log)
        }
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future)
    }

    fn header(id: &str) -> SessionHeader {
        SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from(id),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        }
    }

    fn store() -> Arc<SessionStore> {
        Arc::new(SessionStore::new())
    }

    fn feedback_events(session: &LiveSession) -> Vec<EventEnvelope> {
        session
            .events()
            .into_iter()
            .filter(|event| event.kind == FEEDBACK_EVENT_TYPE)
            .collect()
    }

    #[test]
    fn record_appends_one_trimmed_feedback_event() {
        let sessions = store();
        let session = sessions.create(header("session-1"), Vec::new()).unwrap();
        let service = SessionFeedbackService::new(sessions.clone());
        let result = service
            .record(&SessionFeedbackRecordRequest {
                session_id: "session-1".into(),
                text: Some("  confusing output  ".into()),
                category: None,
            })
            .unwrap();
        assert_eq!(
            record_response(&result),
            json!({"ok": true, "value": {"recorded": true}})
        );
        let events = feedback_events(&session);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].data, json!({"text": "confusing output"}));
        assert_eq!(events[0].seq, SessionSeq::try_from(0).unwrap());
    }

    #[test]
    fn a_remark_without_text_still_records_the_review_request() {
        let sessions = store();
        let session = sessions.create(header("session-2"), Vec::new()).unwrap();
        let service = SessionFeedbackService::new(sessions.clone());
        let result = service
            .record(&SessionFeedbackRecordRequest {
                session_id: "session-2".into(),
                text: Some("   ".into()),
                category: None,
            })
            .unwrap();
        assert!(result.is_ok());
        assert_eq!(feedback_events(&session)[0].data, json!({}));
    }

    #[test]
    fn an_unknown_session_reports_session_not_found_and_records_nothing() {
        let service = SessionFeedbackService::new(store());
        let result = service
            .record(&SessionFeedbackRecordRequest {
                session_id: "missing".into(),
                text: Some("hello".into()),
                category: Some(crate::units::u004c::FeedbackCategory::Other),
            })
            .unwrap();
        assert_eq!(
            record_response(&result),
            json!({
                "ok": false,
                "error": {"code": "session-not-found", "sessionId": "missing"}
            })
        );
    }

    #[test]
    fn the_command_reports_usage_when_the_text_is_blank() {
        let sessions = store();
        let result = block_on(FeedbackCommand {
            sessions: sessions.clone(),
            anonymous_user: Arc::new(|| "anonymous-1".into()),
        }
        .invoke(invocation("session-3", "   ")))
        .unwrap();
        assert_eq!(
            result,
            CommandResult::Error {
                text: "Feedback text is required. Usage: /feedback <text>".into()
            }
        );
    }

    #[test]
    fn the_command_records_the_remark_and_acknowledges_the_anonymous_user() {
        let sessions = store();
        let session = sessions.create(header("session-3"), Vec::new()).unwrap();
        let result = block_on(FeedbackCommand {
            sessions: sessions.clone(),
            anonymous_user: Arc::new(|| "anonymous-1".into()),
        }
        .invoke(invocation("session-3", " slow turn ")))
        .unwrap();
        assert_eq!(
            result,
            CommandResult::Success {
                text: Some(
                    "Feedback recorded for session session-3\nAnonymous user: anonymous-1.".into()
                ),
                source_event_seq: None,
            }
        );
        let events = feedback_events(&session);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].data, json!({"text": "slow turn"}));
    }

    fn invocation(session_id: &str, raw_input: &str) -> CommandInvocation {
        let (_controller, signal) =
            dsh_interaction_commands::units::u007c::AbortController::new();
        CommandInvocation {
            command_id: dsh_interaction_commands::units::u007c::CommandId::new("cmd-1"),
            agent: Arc::new(Agent(ScopeKey::new(session_id))),
            raw_input: raw_input.into(),
            attachments: Vec::new(),
            signal,
        }
    }

    #[test]
    fn mounting_publishes_the_service_and_registers_the_command() {
        let sessions = store();
        let mut runtime = dsh_cordis::Runtime::new();
        block_on(async {
            runtime
                .mount(&SessionsProvider(sessions.clone()))
                .await
                .unwrap();
            runtime.mount(&CommandFeedbackPlugin::default()).await.unwrap();
            assert!(runtime.has(SESSION_FEEDBACK_SERVICE_KEY));
            let commands = runtime
                .get::<CommandRuntime>(COMMANDS_SERVICE_KEY)
                .expect("commands registry is published by the provider");
            let descriptor = commands.find(None, FEEDBACK_COMMAND_NAME).expect("command registered");
            assert_eq!(
                descriptor.definition_id.as_ref().map(CommandDefinitionId::as_str),
                Some(FEEDBACK_COMMAND_DEFINITION_ID)
            );
            assert_eq!(descriptor.description, FEEDBACK_COMMAND_DESCRIPTION);
            runtime.shutdown().await;
        });
    }

    struct SessionsProvider(Arc<SessionStore>);

    #[async_trait]
    impl Plugin for SessionsProvider {
        fn name(&self) -> &'static str {
            "sessions-provider"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(SESSIONS_SERVICE_KEY, self.0.clone())?;
            ctx.provide(COMMANDS_SERVICE_KEY, Arc::new(CommandRuntime::new()))?;
            Ok(())
        }
    }
}
