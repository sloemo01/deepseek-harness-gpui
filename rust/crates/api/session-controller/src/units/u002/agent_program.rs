//! Chats that another agent program answers in place of a model provider, such
//! as Claude Code. The program has its own instructions, tools and context, so
//! nothing of DSH's is added to what such a chat sends.

use std::sync::Arc;

use dsh_core::events::Message;
use dsh_core_agent::Agent;
use dsh_core_agent_loop::{
    BatchToolOutcome, Cancellation, CutReplyHookInput, Failure, ModelAdapter, ModelRoute,
    PreStepDecision, PreStepHookInput, PreparedModel, ReasoningEffortSelector, RequestErrorAction,
    RequestErrorHookInput, RequestFinishHookInput, RequestFinishRetry, RequestHookInput, StepPosition, StepToolBatch, StepTools,
    ToolDefinition, ToolOutcome, ToolRequest, ToolResolver, ToolResult, TurnEvent, TurnHooks,
    TurnSession, TurnStoppingHookInput,
};
use dsh_prelude::{
    async_trait,
    futures::{StreamExt, stream::FuturesOrdered},
};

use super::composer::{AgentHookDispatcher, LiveAgentTurnSession};

pub trait AgentProgram: Send + Sync {
    /// The provider whose models the program runs.
    fn provider(&self) -> &str;
    /// The program's side of one chat, kept while the chat is loaded. Nothing
    /// starts before the first message, and dropping it ends the program.
    fn open(&self, agent: &Arc<Agent>) -> Arc<dyn ProgramChat>;
}

/// As a model, it sends what the chat has said since the last reply and streams
/// the program's next one.
#[async_trait]
pub trait ProgramChat: ModelAdapter {
    /// Waits for the result of a call in that reply. The program runs the call
    /// itself, and its questions about the call are answered here.
    async fn run(&self, call: &ToolRequest, signal: &Cancellation) -> ToolOutcome;
}

pub(super) struct Served {
    provider: String,
    chat: Arc<dyn ProgramChat>,
}

impl Served {
    pub(super) fn open(program: &dyn AgentProgram, agent: &Arc<Agent>) -> Arc<Self> {
        Arc::new(Self {
            provider: program.provider().to_owned(),
            chat: program.open(agent),
        })
    }

    pub(super) fn answers(&self, agent: &Agent) -> bool {
        agent
            .model_current()
            .is_some_and(|model| model.provider == self.provider)
    }
}

pub(super) struct ProgramModel {
    pub served: Arc<Served>,
    pub own: Arc<dyn ModelAdapter>,
}

#[async_trait]
impl ModelAdapter for ProgramModel {
    async fn prepare(
        &self,
        route: &ModelRoute,
        signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        if route.provider == self.served.provider {
            self.served.chat.prepare(route, signal).await
        } else {
            self.own.prepare(route, signal).await
        }
    }

    async fn prepare_selecting_effort(
        &self,
        route: &ModelRoute,
        select: &ReasoningEffortSelector,
        signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        if route.provider == self.served.provider {
            self.served
                .chat
                .prepare_selecting_effort(route, select, signal)
                .await
        } else {
            self.own
                .prepare_selecting_effort(route, select, signal)
                .await
        }
    }
}

pub(super) struct ProgramTools {
    pub served: Arc<Served>,
    pub session: Arc<LiveAgentTurnSession>,
    pub own: Arc<dyn ToolResolver>,
}

#[async_trait]
impl ToolResolver for ProgramTools {
    async fn resolve(
        &self,
        position: StepPosition,
        route: &ModelRoute,
        signal: &Cancellation,
    ) -> Result<Box<dyn StepTools>, Failure> {
        if route.provider != self.served.provider {
            return self.own.resolve(position, route, signal).await;
        }
        Ok(Box::new(ProgramStepTools {
            chat: self.served.chat.clone(),
            session: self.session.clone(),
            position,
        }))
    }
}

struct ProgramStepTools {
    chat: Arc<dyn ProgramChat>,
    session: Arc<LiveAgentTurnSession>,
    position: StepPosition,
}

#[async_trait]
impl StepTools for ProgramStepTools {
    /// The program does not tell which tools it has.
    fn definitions(&self) -> &[ToolDefinition] {
        &[]
    }

    async fn execute(
        &self,
        call: &ToolRequest,
        signal: &Cancellation,
    ) -> Result<ToolOutcome, Failure> {
        Ok(self.chat.run(call, signal).await)
    }

    fn supports_parallel_batch(&self) -> bool {
        true
    }

    /// All calls are written down before any question about them is answered:
    /// the program can already run them at the same time.
    async fn execute_batch(
        &self,
        calls: &[ToolRequest],
        signal: &Cancellation,
    ) -> Result<StepToolBatch, Failure> {
        let position = self.position;
        let mut written = Vec::with_capacity(calls.len());
        for call in calls {
            let event = TurnEvent::ToolCall {
                position,
                call: call.clone(),
            };
            written.push(self.session.commit(event).await?);
        }
        let mut running: FuturesOrdered<_> = calls
            .iter()
            .map(|call| self.chat.run(call, signal))
            .collect();
        let mut outcomes = Vec::with_capacity(calls.len());
        for (call, seq) in calls.iter().zip(written) {
            let outcome = running.next().await.unwrap_or(ToolOutcome::Interrupted);
            let result = match &outcome {
                ToolOutcome::Success { output, .. } => Some(ToolResult::Output(output.clone())),
                ToolOutcome::Failed(error) => Some(ToolResult::Error(error.clone())),
                ToolOutcome::Interrupted => None,
            };
            if let Some(result) = result {
                let call_id = call.id.clone();
                let event = TurnEvent::ToolResult {
                    position,
                    call_id,
                    call_seq: Some(seq),
                    result,
                };
                self.session.commit(event).await?;
            }
            outcomes.push(BatchToolOutcome {
                call_id: call.id.clone(),
                outcome,
            });
        }
        Ok(StepToolBatch {
            outcomes,
            concluded: false,
            additional_contexts: Vec::new(),
            events_committed: true,
            scheduler_failure: None,
        })
    }

    async fn dispose(self: Box<Self>) -> Result<(), Failure> {
        Ok(())
    }
}

/// Keeps DSH's context, compaction, retries and reminders out of the program's chats.
pub(super) struct ProgramHooks {
    pub served: Arc<Served>,
    pub agent: Arc<Agent>,
    pub own: Arc<AgentHookDispatcher>,
}

#[async_trait]
impl TurnHooks for ProgramHooks {
    async fn pre_step(
        &self,
        input: PreStepHookInput,
        fallback_messages: Vec<Message>,
    ) -> Result<PreStepDecision, Failure> {
        if input.model_selection.provider != self.served.provider {
            return self.own.pre_step(input, fallback_messages).await;
        }
        Ok(PreStepDecision::Enter {
            messages: fallback_messages,
            starts_request_series: false,
        })
    }

    async fn request(
        &self,
        input: RequestHookInput,
        proposed: ModelRoute,
    ) -> Result<ModelRoute, Failure> {
        if proposed.provider == self.served.provider {
            return Ok(proposed);
        }
        self.own.request(input, proposed).await
    }

    async fn request_error(
        &self,
        input: RequestErrorHookInput,
    ) -> Result<Option<RequestErrorAction>, Failure> {
        if input.provider == self.served.provider {
            return Ok(None);
        }
        self.own.request_error(input).await
    }

    async fn request_finish(
        &self,
        input: RequestFinishHookInput,
    ) -> Result<Option<RequestFinishRetry>, Failure> {
        if input.config.provider == self.served.provider {
            return Ok(None);
        }
        self.own.request_finish(input).await
    }

    async fn resend_cut_reply(&self, input: CutReplyHookInput) -> bool {
        !self.served.answers(&self.agent) && self.own.resend_cut_reply(input).await
    }

    async fn before_resend(&self, input: CutReplyHookInput) {
        self.own.before_resend(input).await;
    }

    async fn turn_stopping(&self, input: TurnStoppingHookInput) -> Result<(), Failure> {
        self.own.turn_stopping(input).await
    }
}

#[cfg(test)]
#[path = "agent_program_tests.rs"]
mod tests;
