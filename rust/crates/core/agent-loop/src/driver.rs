use crate::{
    AdapterDefaults, BatchToolOutcome, Cancellation, ContentBlock, CutReplyHookInput, Failure, FinishReason, HeaderReason,
    ModelRequest, ModelRoute, PreStepDecision, PreStepHookInput, PreparedModel, RequestErrorAction,
    RequestErrorHookInput, RequestFinishHookInput, RequestHeader, RequestHookInput, StepPosition, StepTools, StreamChunk,
    TOOL_ABORTED_BEFORE_DISPATCH, ToolDefinition, ToolError, ToolOutcome, ToolRequest, ToolResult, TurnEndReason,
    TurnError, TurnEvent, TurnInput, TurnSession, TurnStoppingHookInput, WorkStage,
    assistant_stream::Attempt,
    units::u029a::AssistantStreamAttempt,
    lifecycle::{Progress, Services},
};
use dsh_core::{SessionSeq, events::Message, events::MessageRole, ids::MAX_SAFE_INTEGER};
use dsh_prelude::{futures::StreamExt, tokio};
use std::collections::HashSet;

/// How long a running tool may take to honor Stop before the Turn stops
/// waiting for it. It exceeds the shell's 3 s SIGTERM-to-SIGKILL grace, so a
/// command that ignores SIGTERM is killed and reports its result first.
const STOP_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// Run `work` to completion, unless the Turn is stopped and `work` then takes
/// longer than [`STOP_GRACE`] to finish: a tool that ignores Stop must not keep
/// the chat running. `None` means `work` was dropped unfinished.
async fn until_stopped<F: std::future::Future>(signal: &Cancellation, work: F) -> Option<F::Output> {
    tokio::pin!(work);
    tokio::select! {
        biased;
        output = &mut work => return Some(output),
        _ = signal.cancelled() => {}
    }
    tokio::select! {
        biased;
        output = &mut work => Some(output),
        () = tokio::time::sleep(STOP_GRACE) => {
            eprintln!(
                "[agent] a tool did not stop within {} s of Stop; the turn ends without it",
                STOP_GRACE.as_secs()
            );
            None
        }
    }
}

/// Stages before a step reaches the model that run this long are logged, so a
/// Turn that seems stuck names the stage it waits in.
const SLOW_STAGE: std::time::Duration = std::time::Duration::from_secs(2);

fn report_slow_stage(stage: &str, position: StepPosition, started: std::time::Instant) {
    let elapsed = started.elapsed();
    if elapsed >= SLOW_STAGE {
        eprintln!(
            "[agent] turn {} step {}: {stage} took {} ms",
            position.turn,
            position.step,
            elapsed.as_millis()
        );
    }
}

pub(crate) async fn run_turn(
    services: &Services,
    progress: &mut Progress,
    turn: u64,
    input: TurnInput,
    signal: &Cancellation,
) -> Result<TurnEndReason, TurnError> {
    if let Some(reason) = signal.cause() {
        return Ok(TurnEndReason::Aborted { reason });
    }

    commit(services.session.as_ref(), TurnEvent::TurnStart { turn }).await?;
    progress.last_turn = turn;
    let mut driver = Driver {
        services,
        progress,
        signal,
        route: input.route,
    };
    let result = driver.steps(turn, input.messages).await;
    let reason = if let Some(reason) = signal.cause() {
        TurnEndReason::Aborted { reason }
    } else {
        match &result {
            Ok(reason) => reason.clone(),
            Err(error) => TurnEndReason::Error {
                error: error.failure().clone(),
            },
        }
    };
    let returned = match reason {
        TurnEndReason::Aborted { .. } | TurnEndReason::Error { .. } => services
            .session
            .return_claimed_input()
            .await
            .map_err(|failure| session_error("return claimed input", failure)),
        _ => Ok(()),
    };
    let closed = commit(
        services.session.as_ref(),
        TurnEvent::TurnEnd {
            turn,
            reason: reason.clone(),
        },
    )
    .await
    .map(drop);
    combine(combine(result.map(|_| reason), returned), closed)
}

struct Driver<'a> {
    services: &'a Services,
    progress: &'a mut Progress,
    signal: &'a Cancellation,
    route: ModelRoute,
}

enum StepOutcome {
    Complete,
    Continue,
    MaxTokens,
}

enum ModelStepOutcome {
    Step(StepOutcome),
    RetryableFailure(Failure, Box<RequestFinishHookInput>),
    /// The cut reply is logged as an attempt; its request goes out again.
    Resend,
}

impl Driver<'_> {
    async fn steps(
        &mut self,
        turn: u64,
        messages: Vec<Message>,
    ) -> Result<TurnEndReason, TurnError> {
        let mut messages = messages;
        let mut position = StepPosition { turn, step: 1 };
        if messages.is_empty() {
            messages = self.claim_input(position).await?;
        }
        let mut terminal = None;
        while self.signal.cause().is_none() {
            if messages.iter().any(|message| {
                !matches!(
                    message.role,
                    MessageRole::System | MessageRole::Developer | MessageRole::User
                )
            }) {
                return Err(work(
                    position,
                    WorkStage::StepAdmission,
                    Failure::new("INVALID_INPUT_ROLE", "invalid message role in turn input"),
                ));
            }
            if let Some(failure) = self.services.session.step_refusal() {
                return Err(work(position, WorkStage::StepAdmission, failure));
            }
            self.route = self.services.session.step_route(&self.route);
            let started = std::time::Instant::now();
            // Stop ends the Turn even while tool admission is still waiting.
            let resolved = tokio::select! {
                biased;
                _ = self.signal.cancelled() => None,
                resolved = self.services.tools.resolve(position, &self.route, self.signal) => Some(resolved),
            };
            report_slow_stage("tool admission", position, started);
            let Some(resolved) = resolved else {
                return Ok(TurnEndReason::Completed);
            };
            let tools =
                resolved.map_err(|failure| work(position, WorkStage::ToolAdmission, failure))?;
            let started = std::time::Instant::now();
            let decision_result = async {
                let fallback = self
                    .services
                    .session
                    .prepare_step_input(position, messages.clone())
                    .await
                    .map_err(|failure| session_error("prepare step input", failure))?;
                self.services
                    .hooks
                    .pre_step(
                        PreStepHookInput {
                            position,
                            messages: messages.clone(),
                            signal: self.signal.clone(),
                            model_selection: self.route.clone(),
                        },
                        fallback,
                    )
                    .await
                    .map_err(|failure| work(position, WorkStage::StepAdmission, failure))
            };
            let decision_result = tokio::select! {
                biased;
                _ = self.signal.cancelled() => None,
                decision = decision_result => Some(decision),
            };
            report_slow_stage("step admission", position, started);
            let Some(decision_result) = decision_result else {
                let disposal = tools
                    .dispose()
                    .await
                    .map_err(|failure| work(position, WorkStage::ToolDisposal, failure));
                return combine(Ok(TurnEndReason::Completed), disposal);
            };
            let decision = match decision_result {
                Ok(decision) => decision,
                Err(error) => {
                    let disposal = tools
                        .dispose()
                        .await
                        .map_err(|failure| work(position, WorkStage::ToolDisposal, failure));
                    return combine(Err(error), disposal);
                }
            };
            let (step_messages, starts_series) = match decision {
                PreStepDecision::Reject => {
                    let disposal = tools
                        .dispose()
                        .await
                        .map_err(|failure| work(position, WorkStage::ToolDisposal, failure));
                    return combine(Ok(TurnEndReason::Blocked), disposal);
                }
                PreStepDecision::Enter {
                    messages,
                    starts_request_series,
                } => (messages, starts_request_series),
            };
            if position.step == 1 && step_messages.is_empty() {
                let disposal = tools
                    .dispose()
                    .await
                    .map_err(|failure| work(position, WorkStage::ToolDisposal, failure));
                return combine(Ok(TurnEndReason::Completed), disposal);
            }
            if terminal.is_some() && step_messages.is_empty() {
                let disposal = tools
                    .dispose()
                    .await
                    .map_err(|failure| work(position, WorkStage::ToolDisposal, failure));
                combine(Ok(()), disposal)?;
                return Ok(terminal.expect("terminal checked"));
            }
            let result = self
                .enter_step(position, step_messages, tools.as_ref(), starts_series)
                .await;
            let disposal = tools
                .dispose()
                .await
                .map_err(|failure| work(position, WorkStage::ToolDisposal, failure));
            let outcome = combine(result, disposal)?;
            terminal = match outcome {
                StepOutcome::Complete if terminal != Some(TurnEndReason::MaxTokens) => {
                    Some(TurnEndReason::Completed)
                }
                StepOutcome::MaxTokens => Some(TurnEndReason::MaxTokens),
                StepOutcome::Continue if terminal != Some(TurnEndReason::MaxTokens) => None,
                _ => terminal,
            };
            if self.signal.cause().is_some() {
                return Ok(TurnEndReason::Completed);
            }
            if position.step == MAX_SAFE_INTEGER {
                return Err(work(
                    position,
                    WorkStage::StepAdmission,
                    Failure::new("STEP_LIMIT", "the next step exceeds the session limit"),
                ));
            }
            position.step += 1;
            messages = self.claim_input(position).await?;
            if terminal.is_some() && messages.is_empty() {
                self.services
                    .hooks
                    .turn_stopping(TurnStoppingHookInput {
                        turn,
                        signal: self.signal.clone(),
                    })
                    .await
                    .map_err(|failure| work(position, WorkStage::StepAdmission, failure))?;
                messages = self.claim_input(position).await?;
                if messages.is_empty() {
                    return Ok(terminal.expect("terminal checked"));
                }
            }
        }
        Ok(TurnEndReason::Completed)
    }

    async fn claim_input(&self, position: StepPosition) -> Result<Vec<Message>, TurnError> {
        self.services
            .session
            .claim_step_input(position)
            .await
            .map_err(|failure| session_error("claim step input", failure))
    }

    async fn enter_step(
        &mut self,
        position: StepPosition,
        messages: Vec<Message>,
        tools: &dyn StepTools,
        starts_series: bool,
    ) -> Result<StepOutcome, TurnError> {
        if self.signal.cause().is_some() {
            return Ok(StepOutcome::Complete);
        }
        let session = self.services.session.as_ref();
        commit(session, TurnEvent::StepStart(position)).await?;
        let mut result = self.step(position, messages, tools, starts_series).await;
        if result.is_err() {
            // A tool call without a result would make the next request invalid.
            let recovered = session
                .settle_open_tool_calls()
                .await
                .map_err(|failure| session_error("settle open tool calls", failure));
            result = combine(result, recovered);
        }
        let closed = commit(session, TurnEvent::StepEnd(position))
            .await
            .map(drop);
        combine(result, closed)
    }

    async fn step(
        &mut self,
        position: StepPosition,
        messages: Vec<Message>,
        tools: &dyn StepTools,
        starts_series: bool,
    ) -> Result<StepOutcome, TurnError> {
        if self.signal.cause().is_some() {
            return Ok(StepOutcome::Complete);
        }
        let session = self.services.session.as_ref();
        let mut first_attempt = true;
        loop {
            let selected = self.route.clone();
            let proposed = self
                .services
                .hooks
                .request(
                    RequestHookInput {
                        position,
                        signal: self.signal.clone(),
                    },
                    selected.clone(),
                )
                .await
                .map_err(|failure| work(position, WorkStage::Model, failure))?;
            if proposed.provider != selected.provider
                || proposed.model != selected.model
                || proposed.reasoning_effort != selected.reasoning_effort
            {
                return Err(work(
                    position,
                    WorkStage::Model,
                    Failure::new(
                        "MODEL_ROUTE_CHANGED",
                        "agent/request changed the selected provider, model, or reasoning effort",
                    ),
                ));
            }
            let model = self
                .services
                .model
                .prepare(&proposed, self.signal)
                .await
                .map_err(|failure| work(position, WorkStage::Model, failure))?;
            if self.signal.cause().is_some() {
                return Ok(StepOutcome::Complete);
            }
            let effective = model.route().clone();
            let retry_policy = model.retry_policy();
            if effective.provider != selected.provider
                || effective.model != selected.model
                || (selected.reasoning_effort.is_some()
                    && effective.reasoning_effort != selected.reasoning_effort)
            {
                return Err(work(
                    position,
                    WorkStage::Model,
                    Failure::new(
                        "MODEL_ROUTE_CHANGED",
                        "model preparation changed the admitted route",
                    ),
                ));
            }
            session
                .admit_model_attempt(position, &messages, first_attempt)
                .await
                .map_err(|failure| session_error("admit model attempt", failure))?;
            if self.signal.cause().is_some() {
                return Ok(StepOutcome::Complete);
            }
            let header = RequestHeader {
                config: effective.clone(),
                adapter_defaults: AdapterDefaults::between(&proposed, &effective),
                tools: tools.definitions().to_vec(),
            };
            let generation = session
                .surface_content_generation()
                .map_err(|failure| session_error("project surface generation", failure))?;
            let series = starts_series || generation != self.progress.request_surface_generation;
            let previous = session
                .current_header()
                .await
                .map_err(|failure| session_error("current request header", failure))?;
            let reason = match &previous {
                None => Some(HeaderReason::Initial),
                Some(_) if !self.progress.header_logged => Some(HeaderReason::Resume),
                Some(previous) if *previous != header => Some(HeaderReason::Change),
                Some(_) if series => Some(HeaderReason::Series),
                Some(_) => None,
            };
            if let Some(reason) = reason {
                let header_seq = commit(
                    session,
                    TurnEvent::RequestHeader {
                        header: header.clone(),
                        reason,
                        starts_series: series,
                    },
                )
                .await?;
                if let Some(previous) = &previous {
                    let added = names_missing_from(&header.tools, &previous.tools);
                    let removed = names_missing_from(&previous.tools, &header.tools);
                    if !added.is_empty() || !removed.is_empty() {
                        commit(
                            session,
                            TurnEvent::ToolsChanged {
                                position,
                                header_seq,
                                added,
                                removed,
                            },
                        )
                        .await?;
                    }
                }
                self.progress.header_logged = true;
                self.progress.request_surface_generation = generation;
            }
            session
                .record_request_context(
                    &effective,
                    model.context_window(),
                    model.system_prompt_in_history(),
                )
                .await
                .map_err(|failure| session_error("record request context", failure))?;
            let model_messages = session
                .model_messages()
                .await
                .map_err(|failure| session_error("project model messages", failure))?;
            if self.signal.cause().is_some() {
                return Ok(StepOutcome::Complete);
            }
            let outcome = self
                .model_step(
                    ModelRequest {
                        session_id: self.services.session_id.clone(),
                        position,
                        header,
                        messages: model_messages,
                        tool_history: session
                            .tool_history()
                            .await
                            .map_err(|failure| session_error("read tool history", failure))?,
                    },
                    model,
                    tools,
                    retry_policy.clone(),
                )
                .await?;
            match outcome {
                ModelStepOutcome::Step(outcome) => return Ok(outcome),
                ModelStepOutcome::RetryableFailure(failure, finished) => {
                    let asked = self.services.hooks.request_finish(*finished).await;
                    if self.signal.cause().is_some() {
                        if let Ok(Some(retry)) = asked {
                            // The turn is stopped: nothing more can fail it.
                            let _ = retry.prepare(false).await;
                        }
                        return Ok(StepOutcome::Complete);
                    }
                    if let Some(retry) = asked.map_err(|failure| work(position, WorkStage::Model, failure))? {
                        let prepared = retry.prepare(true).await;
                        if self.signal.cause().is_some() {
                            return Ok(StepOutcome::Complete);
                        }
                        prepared.map_err(|failure| work(position, WorkStage::Model, failure))?;
                        first_attempt = false;
                        continue;
                    }
                    let action = self
                        .services
                        .hooks
                        .request_error(RequestErrorHookInput {
                            position,
                            provider: effective.provider.clone(),
                            failure: failure.clone(),
                            retry_policy,
                            signal: self.signal.clone(),
                        })
                        .await
                        .map_err(|failure| work(position, WorkStage::Model, failure))?;
                    if self.signal.cause().is_some() {
                        return Ok(StepOutcome::Complete);
                    }
                    if action == Some(RequestErrorAction::Retry) {
                        first_attempt = false;
                        continue;
                    }
                    return Err(work(position, WorkStage::Model, failure));
                }
                ModelStepOutcome::Resend => {
                    if self.signal.cause().is_some() {
                        return Ok(StepOutcome::Complete);
                    }
                    first_attempt = false;
                }
            }
        }
    }

    async fn model_step(
        &mut self,
        request: ModelRequest,
        model: Box<dyn PreparedModel>,
        tools: &dyn StepTools,
        retry_policy: Option<dsh_prelude::serde_json::Value>,
    ) -> Result<ModelStepOutcome, TurnError> {
        let session = self.services.session.as_ref();
        let position = request.position;
        let route = request.header.config.clone();
        let start_time = AssistantStreamAttempt::now_millis();
        let mut stream = model
            .stream(request, self.signal.clone())
            .map_err(|failure| work(position, WorkStage::Model, failure))?;
        if self.signal.cause().is_some() {
            return Ok(ModelStepOutcome::Step(StepOutcome::Complete));
        }
        let mut attempt =
            Attempt::start(&self.services.session_id, position, session, self.progress);
        let mut stream_failure = None;
        loop {
            let next = tokio::select! {
                biased;
                _ = self.signal.cancelled() => break,
                next = stream.next() => next,
            };
            match next {
                Some(Ok(chunk)) => {
                    if self.signal.cause().is_some() {
                        break;
                    }
                    let finished = matches!(chunk, StreamChunk::Finish { .. });
                    attempt.push(chunk, session, self.progress);
                    if finished {
                        break;
                    }
                }
                Some(Err(failure)) => {
                    stream_failure = Some(failure);
                    break;
                }
                None => break,
            }
        }
        drop(stream);
        let failed = stream_failure.is_some()
            || matches!(attempt.finish(), FinishReason::Aborted { .. } | FinishReason::Error { .. });
        let finished = RequestFinishHookInput {
            position,
            attempt_id: attempt.attempt_id(),
            config: route.clone(),
            reason: stream_failure
                .clone()
                .map_or_else(|| attempt.finish(), |failure| FinishReason::Error { failure }),
            usage: attempt.usage(),
            start_time,
            end_time: AssistantStreamAttempt::now_millis().max(start_time),
            retry_policy,
            signal: self.signal.clone(),
        };
        // A failed request is told once it is logged.
        if !failed && self.signal.cause().is_none() {
            let asked = self.services.hooks.request_finish(finished.clone()).await;
            let stopped = self.signal.cause().is_some();
            match asked {
                Ok(Some(retry)) if stopped => {
                    let _ = retry.prepare(false).await;
                }
                Ok(Some(retry)) => {
                    attempt.settle(session, self.progress, route, None).await?;
                    let send = self.signal.cause().is_none();
                    let prepared = retry.prepare(send).await;
                    if self.signal.cause().is_none() {
                        prepared.map_err(|failure| work(position, WorkStage::Model, failure))?;
                    }
                    return Ok(ModelStepOutcome::Resend);
                }
                Err(failure) if !stopped => {
                    attempt.settle(session, self.progress, route, None).await?;
                    return Err(work(position, WorkStage::Model, failure));
                }
                Ok(None) | Err(_) => {}
            }
        }
        let lowered = matches!(attempt.finish(), FinishReason::MaxTokens { max_tokens: Some(_) });
        if lowered && stream_failure.is_none() && self.signal.cause().is_none() {
            let input = CutReplyHookInput { position, signal: self.signal.clone() };
            let resend = self.services.hooks.resend_cut_reply(input.clone()).await;
            if resend && self.signal.cause().is_none() {
                attempt.settle(session, self.progress, route, None).await?;
                if self.signal.cause().is_none() {
                    self.services.hooks.before_resend(input).await;
                }
                return Ok(ModelStepOutcome::Resend);
            }
        }
        let interrupted = self.signal.cause().is_some();
        let max_tokens = matches!(attempt.finish(), FinishReason::MaxTokens { .. });
        let failure = stream_failure.clone().or_else(|| match attempt.finish() {
            FinishReason::Aborted { ref failure } | FinishReason::Error { ref failure } => {
                Some(failure.clone())
            }
            _ => None,
        });
        let provider_failure = failure.clone();
        let mut content = if interrupted || failure.is_none() {
            attempt.content(interrupted)
        } else {
            None
        };
        let mut calls = Vec::new();
        let mut ids = HashSet::new();
        if let Some(content) = &content {
            for block in &content.blocks {
                if let ContentBlock::ToolCall(call) = block {
                    ids.insert(call.id.clone());
                    calls.push(call.clone());
                }
            }
        }
        let duplicate_calls = ids.len() != calls.len();
        let result = if duplicate_calls {
            content = None;
            Err(work(
                position,
                WorkStage::Model,
                Failure::new(
                    "DUPLICATE_TOOL_CALL_ID",
                    "the model reused a tool call identity",
                ),
            ))
        } else {
            match failure {
                Some(failure) => Err(work(position, WorkStage::Model, failure)),
                None => Ok(()),
            }
        };
        let settlement = attempt
            .settle(session, self.progress, route.clone(), content)
            .await;
        if let Err(error) = combine(result, settlement) {
            let direct_provider_failure = match (&error, &provider_failure) {
                (
                    TurnError::Work {
                        position: error_position,
                        stage: WorkStage::Model,
                        failure: actual,
                    },
                    Some(expected),
                ) if *error_position == position && actual == expected && !duplicate_calls => {
                    Some(expected.clone())
                }
                _ => None,
            };
            if let Some(failure) = direct_provider_failure
                && failure.provider.thrown.is_none()
                && self.signal.cause().is_none()
            {
                return Ok(ModelStepOutcome::RetryableFailure(failure, Box::new(finished)));
            }
            return Err(error);
        }
        if max_tokens {
            return Ok(ModelStepOutcome::Step(StepOutcome::MaxTokens));
        }
        if calls.is_empty() {
            return Ok(ModelStepOutcome::Step(StepOutcome::Complete));
        }
        return self
            .run_tools(position, tools, &calls)
            .await
            .map(ModelStepOutcome::Step);
    }

    async fn run_tools(
        &mut self,
        position: StepPosition,
        tools: &dyn StepTools,
        calls: &[ToolRequest],
    ) -> Result<StepOutcome, TurnError> {
        if tools.supports_parallel_batch() {
            return self.run_tool_batch(position, tools, calls).await;
        }
        let session = self.services.session.as_ref();
        let mut concluded = false;
        for (index, call) in calls.iter().enumerate() {
            if self.signal.cause().is_some() {
                self.abort_before_dispatch(position, &calls[index..])
                    .await?;
                return Ok(StepOutcome::Complete);
            }
            let seq = commit(
                session,
                TurnEvent::ToolCall {
                    position,
                    call: call.clone(),
                },
            )
            .await?;
            let outcome = if self.signal.cause().is_some() {
                Ok(ToolOutcome::Failed(aborted_before_dispatch_error()))
            } else {
                match until_stopped(self.signal, tools.execute(call, self.signal)).await {
                    Some(outcome) => outcome,
                    None => {
                        self.recover_cancelled_tools(position, &calls[index..], Some(seq))
                            .await?;
                        return Ok(StepOutcome::Complete);
                    }
                }
            };
            let result = match outcome {
                Ok(ToolOutcome::Success {
                    output,
                    concludes_turn,
                }) => {
                    concluded |= concludes_turn;
                    ToolResult::Output(output)
                }
                Ok(ToolOutcome::Failed(error)) => ToolResult::Error(error),
                Ok(ToolOutcome::Interrupted) if self.signal.cause().is_some() => {
                    self.recover_cancelled_tools(position, &calls[index..], Some(seq))
                        .await?;
                    return Ok(StepOutcome::Complete);
                }
                outcome => {
                    let failure = outcome.err().unwrap_or_else(unknown_tool_failure);
                    let error = work(position, WorkStage::ToolExecution, failure);
                    let recovery = self
                        .recover_tools(position, &calls[index..], Some(seq))
                        .await;
                    return combine(Err(error), recovery);
                }
            };
            commit(
                session,
                TurnEvent::ToolResult {
                    position,
                    call_id: call.id.clone(),
                    call_seq: Some(seq),
                    result,
                },
            )
            .await?;
        }
        Ok(if concluded {
            StepOutcome::Complete
        } else {
            StepOutcome::Continue
        })
    }

    async fn run_tool_batch(
        &mut self,
        position: StepPosition,
        tools: &dyn StepTools,
        calls: &[ToolRequest],
    ) -> Result<StepOutcome, TurnError> {
        let Some(batch) = until_stopped(self.signal, tools.execute_batch(calls, self.signal)).await
        else {
            // Stopped, and a tool ignored it: give every open call a result so
            // the next request stays valid, and end the step.
            self.services
                .session
                .settle_open_tool_calls()
                .await
                .map_err(|failure| session_error("settle open tool calls", failure))?;
            return Ok(StepOutcome::Complete);
        };
        let batch =
            batch.map_err(|failure| work(position, WorkStage::ToolExecution, failure))?;
        let session = self.services.session.as_ref();
        let mut settled = HashSet::new();
        let mut interrupted = Vec::new();
        let mut interrupted_without_cancellation = false;
        let mut concluded = batch.concluded;
        for BatchToolOutcome { call_id, outcome } in batch.outcomes {
            let Some(call) = calls.iter().find(|call| call.id == call_id) else {
                return Err(work(
                    position,
                    WorkStage::ToolExecution,
                    Failure::new(
                        "TOOL_BATCH_UNKNOWN_CALL",
                        "the batch executor returned an outcome for an unknown tool call",
                    ),
                ));
            };
            let mut call_seq = None;
            if !batch.events_committed {
                call_seq = Some(
                    commit(
                        session,
                        TurnEvent::ToolCall {
                            position,
                            call: call.clone(),
                        },
                    )
                    .await?,
                );
            }
            match outcome {
                ToolOutcome::Success {
                    output,
                    concludes_turn,
                } => {
                    concluded |= concludes_turn;
                    settled.insert(call_id.clone());
                    if !batch.events_committed {
                        commit(
                            session,
                            TurnEvent::ToolResult {
                                position,
                                call_id: call_id.clone(),
                                call_seq,
                                result: ToolResult::Output(output),
                            },
                        )
                        .await?;
                    }
                }
                ToolOutcome::Failed(error) => {
                    settled.insert(call_id.clone());
                    if !batch.events_committed {
                        commit(
                            session,
                            TurnEvent::ToolResult {
                                position,
                                call_id: call_id.clone(),
                                call_seq,
                                result: ToolResult::Error(error),
                            },
                        )
                        .await?;
                    }
                }
                ToolOutcome::Interrupted => {
                    interrupted.push((call.clone(), call_seq));
                    interrupted_without_cancellation |= self.signal.cause().is_none();
                }
            }
        }

        let missing = calls
            .iter()
            .filter(|call| {
                !settled.contains(&call.id)
                    && !interrupted
                        .iter()
                        .any(|(interrupted_call, _)| interrupted_call.id == call.id)
            })
            .cloned()
            .collect::<Vec<_>>();
        if !interrupted.is_empty() || self.signal.cause().is_some() {
            for (call, call_seq) in interrupted {
                self.recover_tools(position, &[call], call_seq).await?;
            }
            for call in missing {
                self.recover_tools(position, &[call], None).await?;
            }
            if interrupted_without_cancellation {
                return Err(work(
                    position,
                    WorkStage::ToolExecution,
                    unknown_tool_failure(),
                ));
            }
            return Ok(StepOutcome::Complete);
        }

        if let Some(failure) = batch.scheduler_failure {
            for call in missing {
                self.recover_tools(position, &[call], None).await?;
            }
            return Err(work(position, WorkStage::ToolExecution, failure));
        }
        if settled.len() != calls.len() {
            for call in missing {
                self.recover_tools(position, &[call], None).await?;
            }
        }
        Ok(if concluded {
            StepOutcome::Complete
        } else {
            StepOutcome::Continue
        })
    }

    async fn recover_cancelled_tools(
        &self,
        position: StepPosition,
        calls: &[ToolRequest],
        call_seq: Option<SessionSeq>,
    ) -> Result<(), TurnError> {
        let skip_from = if call_seq.is_some() { 1 } else { 0 };
        if let Some(call_seq) = call_seq {
            commit(
                self.services.session.as_ref(),
                TurnEvent::ToolResult {
                    position,
                    call_id: calls[0].id.clone(),
                    call_seq: Some(call_seq),
                    result: ToolResult::Error(unknown_tool_error()),
                },
            )
            .await?;
        }
        self.abort_before_dispatch(position, &calls[skip_from..])
            .await
    }

    async fn abort_before_dispatch(
        &self,
        position: StepPosition,
        calls: &[ToolRequest],
    ) -> Result<(), TurnError> {
        for call in calls {
            let call_seq = commit(
                self.services.session.as_ref(),
                TurnEvent::ToolCall {
                    position,
                    call: call.clone(),
                },
            )
            .await?;
            commit(
                self.services.session.as_ref(),
                TurnEvent::ToolResult {
                    position,
                    call_id: call.id.clone(),
                    call_seq: Some(call_seq),
                    result: ToolResult::Error(aborted_before_dispatch_error()),
                },
            )
            .await?;
        }
        Ok(())
    }

    async fn recover_tools(
        &self,
        position: StepPosition,
        calls: &[ToolRequest],
        mut call_seq: Option<SessionSeq>,
    ) -> Result<(), TurnError> {
        for call in calls {
            let call_seq = call_seq.take();
            let error = if call_seq.is_some() {
                unknown_tool_error()
            } else {
                tool_not_started_error()
            };
            commit(
                self.services.session.as_ref(),
                TurnEvent::ToolResult {
                    position,
                    call_id: call.id.clone(),
                    call_seq,
                    result: ToolResult::Error(error),
                },
            )
            .await?;
        }
        Ok(())
    }
}

fn text_content(text: &str) -> Vec<dsh_prelude::serde_json::Value> {
    vec![dsh_prelude::serde_json::json!({ "type": "text", "text": text })]
}

fn recovery_error(name: &'static str, code: &'static str, text: &'static str) -> ToolError {
    ToolError::with_info(text, name, code, None, text_content(text))
}

fn aborted_before_dispatch_error() -> ToolError {
    ToolError::with_info(
        "tool call aborted before dispatch",
        "AbortError",
        TOOL_ABORTED_BEFORE_DISPATCH,
        None,
        text_content("Error: tool call aborted before dispatch"),
    )
}

fn unknown_tool_error() -> ToolError {
    recovery_error(
        "ToolOutcomeUnknownError",
        "TOOL_OUTCOME_UNKNOWN",
        "The tool call was interrupted after it was recorded, but no result was durably recorded. Its outcome is unknown. Decide whether to retry from the tool semantics: retry only if the operation is read-only or idempotent; if it may have side effects, first verify external state or ask the user. Do not retry blindly.",
    )
}

fn tool_not_started_error() -> ToolError {
    recovery_error(
        "ToolNotStartedError",
        "TOOL_NOT_STARTED",
        "The tool call was interrupted before the Harness recorded it as started. Retry it if it is still needed.",
    )
}

fn unknown_tool_failure() -> Failure {
    let mut failure = Failure::new(
        "TOOL_OUTCOME_UNKNOWN",
        "The tool call was interrupted after it was recorded, but no result was durably recorded. Its outcome is unknown. Decide whether to retry from the tool semantics: retry only if the operation is read-only or idempotent; if it may have side effects, first verify external state or ask the user. Do not retry blindly.",
    );
    failure.name = Some("ToolOutcomeUnknownError".into());
    failure
}

/// Names in `tools` that `others` does not declare, in the order of `tools`.
fn names_missing_from(tools: &[ToolDefinition], others: &[ToolDefinition]) -> Vec<String> {
    let known: HashSet<&str> = others.iter().map(|tool| tool.name.as_str()).collect();
    tools
        .iter()
        .filter(|tool| !known.contains(tool.name.as_str()))
        .map(|tool| tool.name.clone())
        .collect()
}

pub(crate) async fn commit(
    session: &dyn TurnSession,
    event: TurnEvent,
) -> Result<SessionSeq, TurnError> {
    let operation = event.kind();
    session
        .commit(event)
        .await
        .map_err(|failure| session_error(operation, failure))
}

fn session_error(operation: &'static str, failure: Failure) -> TurnError {
    TurnError::Session { operation, failure }
}

fn work(position: StepPosition, stage: WorkStage, failure: Failure) -> TurnError {
    TurnError::Work {
        position,
        stage,
        failure,
    }
}

fn combine<T>(
    primary: Result<T, TurnError>,
    settlement: Result<(), TurnError>,
) -> Result<T, TurnError> {
    match (primary, settlement) {
        (Err(primary), Err(settlement)) => Err(TurnError::Settlement {
            primary: Box::new(primary),
            settlement: Box::new(settlement),
        }),
        (primary, Ok(())) => primary,
        (Ok(_), Err(error)) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_event_serializes_oracle_camel_case_shape() {
        let retry = crate::LlmRetryEvent {
            retry_id: "retry-id".into(),
            turn: 1,
            step: 2,
            provider: "fixture".into(),
            mode: "normal".into(),
            policy_key: "policy".into(),
            retry: 1,
            max_retries: Some(2),
            delay_ms: 1.5,
            failure: Failure::new("RATE_LIMIT", "slow down"),
        };
        let value = dsh_prelude::serde_json::to_value(&retry).unwrap();
        assert_eq!(value["retryId"], "retry-id");
        assert_eq!(value["policyKey"], "policy");
        assert_eq!(value["maxRetries"], 2);
        assert_eq!(value["delayMs"], 1.5);
        assert_eq!(value["failure"]["code"], "RATE_LIMIT");
    }
}
