//! First-party slash-command handlers bound to the native live-agent command plane.
//!
//! The interaction-command runtime owns parsing, catalog metadata, lifecycle
//! logging, attachment admission, and cancellation. This module owns the
//! behavior of the built-in commands whose durable state is the receiving
//! session log itself. The implementations deliberately reuse the ported
//! oracle command logic (`command-goal`, `plan-mode`, `permission-presets`)
//! instead of paraphrasing their grammars or user-visible copy.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{Value, json};

use dsh_api_session_controller::units::u002::live::LiveAgentHost;
use dsh_core::ids::SessionId as CoreSessionId;
use dsh_core_agent::{Agent, UserMessage};
use dsh_interaction_commands::units::u007c::{
    CommandDefinition, CommandDefinitionId, CommandHandler, CommandInputDescriptor,
    CommandInvocation, CommandRegistration as InteractionCommandRegistration, CommandResult,
    CommandRuntime,
};
use dsh_interaction_permission_presets::units::u006b::service::{
    CommandOutcome as PermissionCommandOutcome, PermissionPresetService, PermissionPresetsConfig,
    PresetTable, set_approval_policy, volatile_constant,
};
use dsh_interaction_permission_presets::units::u006b::session::{
    LiveSessions, PermissionSession, SessionEventView,
};
use dsh_interaction_permission_presets::units::u006b::types::{
    ApprovalPolicy, PresetSpec, SandboxMode,
};
use dsh_plan_plan_mode::units::u032b::{
    PlanCommandResult, PlanModeConfig, PlanModeController, PlanSessionFacade, PlanSessionKey,
    PlanUnitState, PlanUserMessage, decode_projection_event, plan_mode_event_data,
    plan_unit_initial_state,
};

const EXPORT_REQUESTED: &str = "Session log download requested.";
const EXPORT_ARGS_ERROR: &str = "The Web /export command does not accept a path.";

/// Deployment plan guidance copied verbatim from the oracle web/base bundle.
const PLAN_SECTION: &str = "You are in plan mode. Stay in plan mode until the user approves your plan through exit_plan_mode or switches the session mode. Imperative language to implement changes means plan the implementation, not execute it. A user's conversational agreement — including an answer confirming something you asked — approves nothing and does not end plan mode; fold the confirmed decision into the plan and submit it through exit_plan_mode.\n\nExplore first. Use non-mutating reads, searches, static analysis, and checks to ground the plan in the actual repository. Do not edit or write files, change configuration, run formatters or code generation that rewrites tracked files, commit, or otherwise carry out the plan. Prefer existing functions and patterns over new machinery.\n\nThe tool catalog stays the same across modes for request-cache stability. These plan-mode rules override any later tool description or guidance that suggests using mutation tools; those tools remain listed to keep the tool catalog unchanged. Do not use todo_write to track this planning phase: it tracks implementation after an approved plan, while the plan itself belongs in exit_plan_mode.\n\nResolve discoverable facts by inspection. Use ask_user_question only for user-owned choices or material ambiguity that inspection cannot answer. Do not ask the user where code lives or how current behavior works when you can find out.\n\nMake the plan decision-complete: state the goal and success criteria; group implementation changes by subsystem; identify public API, schema, and data-flow changes; cover edge cases, failure modes, tests, acceptance criteria, and explicit assumptions. Keep it concise enough to review but detailed enough that another engineer can implement it without making design decisions.\n\nWhen ready, call exit_plan_mode with the complete plan markdown, starting with a # title. Make exit_plan_mode the only and final tool call in that assistant response: it presents the plan for approval, and implementation begins only in a later step after approval. Do not paste the final plan as a plain reply or ask \"should I proceed?\" through prose or ask_user_question. If review rejects it, incorporate the feedback and present again. If the review channel is unavailable or aborted, stay in plan mode and ask the user to switch modes manually; do not proceed with implementation.";

fn command_input(hint: &str, attachments: bool) -> CommandInputDescriptor {
    CommandInputDescriptor {
        hint: hint.to_owned(),
        attachments: attachments.then_some(true),
    }
}

fn unsupported(
    name: &'static str,
) -> Result<CommandResult, Box<dyn std::error::Error + Send + Sync>> {
    Err(Box::new(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        format!("command execution for \"/{name}\" is not composed in the Rust host"),
    )))
}

fn error_text(error: impl std::fmt::Display) -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(std::io::Error::new(
        std::io::ErrorKind::Other,
        error.to_string(),
    ))
}

fn next_mutation_ms(previous: f64) -> f64 {
    now_ms().max(previous + 1.0)
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as f64)
        .unwrap_or(0.0)
}

/// Shared process-local command behavior. Activation state and pending plan
/// selections are process-local in the oracle, so they live here rather than
/// in durable session state.
pub struct NativeCommandHandlerContext {
    host: LiveAgentHost,
    permission: Arc<PermissionPresetService>,
    plan: Arc<Mutex<PlanModeController>>,
    goal_activation:
        Arc<Mutex<HashMap<String, dsh_goal_command_goal::units::u035b::GoalActivation>>>,
}

struct NoLiveSessions;

impl LiveSessions for NoLiveSessions {
    fn get(&self, _id: &CoreSessionId) -> Option<Arc<dyn PermissionSession>> {
        None
    }
}

impl NativeCommandHandlerContext {
    pub fn new(host: LiveAgentHost) -> Result<Self, String> {
        let presets = PresetTable::new(vec![
            (
                "read-only".to_owned(),
                PresetSpec {
                    sandbox: SandboxMode::ReadOnly,
                    approval: ApprovalPolicy::Ask,
                    name: None,
                    description: None,
                },
            ),
            (
                "workspace-write".to_owned(),
                PresetSpec {
                    sandbox: SandboxMode::WorkspaceWrite,
                    approval: ApprovalPolicy::Ask,
                    name: None,
                    description: None,
                },
            ),
            (
                "danger-full-access".to_owned(),
                PresetSpec {
                    sandbox: SandboxMode::DangerFullAccess,
                    approval: ApprovalPolicy::Never,
                    name: None,
                    description: None,
                },
            ),
        ]);
        let permission = PermissionPresetService::new(
            PermissionPresetsConfig {
                presets: Some(presets),
                default_preset: volatile_constant(None),
            },
            Some(SandboxMode::WorkspaceWrite),
            Some(ApprovalPolicy::Ask),
            Arc::new(NoLiveSessions),
        )
        .map_err(|error| error.to_string())?;
        permission
            .activate(&[])
            .map_err(|error| error.to_string())?;
        let mut plan = PlanModeController::new(PlanModeConfig {
            section: PLAN_SECTION.to_owned(),
        })?;
        plan.mark_projection_ready();
        Ok(Self {
            host,
            permission: Arc::new(permission),
            plan: Arc::new(Mutex::new(plan)),
            goal_activation: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    fn agent(
        &self,
        invocation: &CommandInvocation,
    ) -> Result<Arc<Agent>, Box<dyn std::error::Error + Send + Sync>> {
        let id = invocation.agent.session_id().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "command agent has no session identity",
            )
        })?;
        self.host
            .live_registry()
            .get(&CoreSessionId::from(id.as_str()))
            .ok_or_else(|| error_text(format!("activated agent missing from live registry: {id}")))
    }
}

fn current_approval_policy(session: &dyn PermissionSession) -> ApprovalPolicy {
    session
        .events()
        .iter()
        .rev()
        .find_map(|event| {
            (event.kind == "approval/policy")
                .then(|| event.data.get("policy").and_then(Value::as_str))
                .flatten()
        })
        .map(|policy| match policy {
            "never" => ApprovalPolicy::Never,
            _ => ApprovalPolicy::Ask,
        })
        .unwrap_or(ApprovalPolicy::Ask)
}

fn approval_notice_name(policy: ApprovalPolicy) -> &'static str {
    match policy {
        ApprovalPolicy::Ask => "ask the user for approval",
        ApprovalPolicy::Never => "never ask the user for approval",
    }
}

struct AgentPermissionSession {
    agent: Arc<Agent>,
}

impl PermissionSession for AgentPermissionSession {
    fn id(&self) -> CoreSessionId {
        self.agent.id()
    }

    fn append(&self, kind: &str, data: Value) {
        self.agent
            .append_event(kind, data)
            .expect("permission events are valid durable appends");
    }

    fn events(&self) -> Vec<SessionEventView> {
        self.agent
            .events()
            .into_iter()
            .map(|event| SessionEventView {
                kind: event.kind,
                data: event.data,
            })
            .collect()
    }
}

struct AgentPlanSession {
    agent: Arc<Agent>,
}

impl AgentPlanSession {
    fn message_value(message: PlanUserMessage) -> Result<UserMessage, dsh_core_agent::AgentError> {
        UserMessage::from_value(serde_json::to_value(message).unwrap_or(Value::Null))
    }
}

impl PlanSessionFacade for AgentPlanSession {
    fn session_key(&self) -> PlanSessionKey {
        PlanSessionKey::new(self.agent.id().as_str())
    }

    fn plan_projection_state(&self) -> anyhow::Result<PlanUnitState> {
        let mut state = plan_unit_initial_state();
        for event in self.agent.events() {
            let decoded = decode_projection_event(&event.kind, &event.data)?;
            state = dsh_plan_plan_mode::units::u032b::apply_plan_projection(&state, &decoded);
        }
        Ok(state)
    }

    fn has_open_turn(&self) -> bool {
        self.agent.turn_boundary().open_turn_start_seq.is_some()
    }

    fn append_plan_mode(&mut self, active: bool) -> anyhow::Result<()> {
        self.agent
            .append_event("plan/mode", plan_mode_event_data(active))
            .map(|_| ())
            .map_err(|error| anyhow::anyhow!(error.to_string()))
    }

    fn inject_user_message(&mut self, message: PlanUserMessage) -> anyhow::Result<()> {
        let message =
            Self::message_value(message).map_err(|error| anyhow::anyhow!(error.to_string()))?;
        self.agent
            .inject(message)
            .map_err(|error| anyhow::anyhow!(error.to_string()))
    }

    fn steer_user_message(&mut self, message: PlanUserMessage) -> anyhow::Result<()> {
        let message =
            Self::message_value(message).map_err(|error| anyhow::anyhow!(error.to_string()))?;
        self.agent
            .steer(message)
            .map_err(|error| anyhow::anyhow!(error.to_string()))
    }
}

fn goal_activation_label(
    value: dsh_goal_command_goal::units::u035b::GoalActivation,
) -> dsh_goal_command_goal::units::u035b::GoalActivation {
    value
}

struct BackendGoalDomain {
    agent: Arc<Agent>,
    activation: Arc<Mutex<HashMap<String, dsh_goal_command_goal::units::u035b::GoalActivation>>>,
}

type CmdGoalView = dsh_goal_command_goal::units::u035b::GoalView;
type CmdGoalError = dsh_goal_command_goal::units::u035b::GoalError;
type CmdGoalRef = dsh_goal_command_goal::units::u035b::GoalRef;
use dsh_goal_command_goal::units::u035b::{GoalActivation as CmdActivation, GoalPhase as CmdPhase};

impl BackendGoalDomain {
    fn activation(&self) -> CmdActivation {
        self.activation
            .lock()
            .expect("goal activation poisoned")
            .get(self.agent.id().as_str())
            .copied()
            .unwrap_or(CmdActivation::Disarmed)
    }

    fn set_activation(&self, activation: CmdActivation) {
        self.activation
            .lock()
            .expect("goal activation poisoned")
            .insert(self.agent.id().as_str().to_owned(), activation);
    }

    fn fold(
        &self,
    ) -> Result<
        (
            Option<dsh_goal_goal::units::u039b::GoalSnapshot>,
            u64,
            f64,
            f64,
        ),
        CmdGoalError,
    > {
        let events = self.agent.events();
        let mut typed = Vec::new();
        for event in &events {
            match event.kind.as_str() {
                "goal/change" => typed.push(dsh_goal_goal::units::u039b::GoalEvent::Change {
                    seq: event.seq.get(),
                    data: &event.data,
                }),
                "user/message" => {
                    let source = event.data.get("source");
                    typed.push(dsh_goal_goal::units::u039b::GoalEvent::UserMessage {
                        seq: event.seq.get(),
                        source_kind: source
                            .and_then(|source| source.get("kind"))
                            .and_then(Value::as_str)
                            .unwrap_or(""),
                        goal_id: source
                            .and_then(|source| source.get("goalId"))
                            .and_then(Value::as_str),
                        revision: source
                            .and_then(|source| source.get("revision"))
                            .and_then(Value::as_u64),
                        round: source
                            .and_then(|source| source.get("round"))
                            .and_then(Value::as_u64),
                    });
                }
                _ => typed.push(dsh_goal_goal::units::u039b::GoalEvent::Other),
            }
        }
        let folded = dsh_goal_goal::units::u039b::fold_goal(&typed)
            .map_err(|error| CmdGoalError::corrupt(error))?;
        Ok((
            folded.goal,
            folded.rounds_started,
            folded.created_at.unwrap_or(0.0),
            folded.updated_at.unwrap_or(0.0),
        ))
    }

    fn current(&self) -> Result<Option<CmdGoalView>, CmdGoalError> {
        let (goal, rounds, created, updated) = self.fold()?;
        Ok(goal.map(|goal| CmdGoalView {
            id: goal.id,
            revision: goal.revision,
            objective: goal.objective,
            phase: match goal.phase {
                dsh_goal_goal::units::u039b::GoalPhase::Active => CmdPhase::Active,
                dsh_goal_goal::units::u039b::GoalPhase::Paused => CmdPhase::Paused,
                dsh_goal_goal::units::u039b::GoalPhase::Blocked => CmdPhase::Blocked,
                dsh_goal_goal::units::u039b::GoalPhase::Complete => CmdPhase::Complete,
            },
            activation: goal_activation_label(self.activation()),
            rounds_started: rounds,
            max_goal_rounds: goal.max_goal_rounds,
            blocked_reason: goal.blocked_reason.map(|reason| {
                dsh_goal_command_goal::units::u035b::BlockedReason {
                    code: reason.code,
                    message: reason.message,
                }
            }),
        }))
    }

    fn append_snapshot(
        &mut self,
        operation: &str,
        mut goal: dsh_goal_goal::units::u039b::GoalSnapshot,
        rounds_started: u64,
        created_at: f64,
        updated_at: f64,
        activation: CmdActivation,
    ) -> Result<CmdGoalView, CmdGoalError> {
        if operation != "create" {
            goal.revision += 1;
        }
        let blocked = goal
            .blocked_reason
            .clone()
            .map(|reason| json!({"code":reason.code,"message":reason.message}));
        let mut goal_json = json!({
            "id": goal.id,
            "revision": goal.revision,
            "objective": goal.objective,
            "phase": goal.phase.as_str(),
            "maxGoalRounds": goal.max_goal_rounds,
        });
        if let Some(blocked) = blocked {
            goal_json
                .as_object_mut()
                .expect("object")
                .insert("blockedReason".into(), blocked);
        }
        let payload = json!({
            "kind":"goal/change",
            "version":1,
            "operation":operation,
            "goal":goal_json,
            "roundsStarted":rounds_started,
            "createdAt":created_at as u64,
            "updatedAt":updated_at as u64,
        });
        self.agent
            .append_event("goal/change", payload)
            .map_err(|error| CmdGoalError::new(error.to_string(), "GOAL_APPEND_FAILED"))?;
        self.set_activation(activation);
        self.current()?
            .ok_or_else(|| CmdGoalError::corrupt("goal mutation did not fold"))
    }

    fn transition(
        &mut self,
        reference: &CmdGoalRef,
        operation: &str,
        phase: dsh_goal_goal::units::u039b::GoalPhase,
        activation: CmdActivation,
    ) -> Result<CmdGoalView, CmdGoalError> {
        let current = self
            .current()?
            .ok_or_else(|| CmdGoalError::new("no current goal", "GOAL_NOT_FOUND"))?;
        if current.id != reference.id || current.revision != reference.revision {
            return Err(CmdGoalError::new(
                "stale goal revision",
                "GOAL_STALE_REVISION",
            ));
        }
        let (_, rounds, created, updated) = self.fold()?;
        if operation == "pause" && current.phase != CmdPhase::Active {
            return Err(CmdGoalError::new(
                "invalid transition",
                "GOAL_INVALID_TRANSITION",
            ));
        }
        if operation == "resume"
            && (!matches!(
                current.phase,
                CmdPhase::Active | CmdPhase::Paused | CmdPhase::Blocked
            ) || (current.phase == CmdPhase::Active
                && self.activation() == CmdActivation::Armed)
                || rounds >= current.max_goal_rounds)
        {
            return Err(CmdGoalError::new(
                "invalid transition",
                "GOAL_INVALID_TRANSITION",
            ));
        }
        let snapshot = dsh_goal_goal::units::u039b::GoalSnapshot {
            id: current.id,
            revision: current.revision,
            objective: current.objective,
            phase,
            blocked_reason: None,
            max_goal_rounds: current.max_goal_rounds,
        };
        self.append_snapshot(
            operation,
            snapshot,
            rounds,
            created,
            next_mutation_ms(updated),
            activation,
        )
    }
}

impl dsh_goal_command_goal::units::u035b::GoalDomain for BackendGoalDomain {
    fn get(&mut self) -> Result<Option<CmdGoalView>, CmdGoalError> {
        self.current()
    }

    fn create(&mut self, objective: &str) -> Result<CmdGoalView, CmdGoalError> {
        let snapshot = dsh_goal_goal::units::u039b::GoalSnapshot {
            id: format!("goal-{}", uuid::Uuid::new_v4()),
            revision: 1,
            objective: objective.trim().to_owned(),
            phase: dsh_goal_goal::units::u039b::GoalPhase::Active,
            blocked_reason: None,
            max_goal_rounds: 256,
        };
        let now = now_ms();
        self.append_snapshot("create", snapshot, 0, now, now, CmdActivation::Armed)
    }

    fn edit(
        &mut self,
        reference: &CmdGoalRef,
        objective: &str,
    ) -> Result<CmdGoalView, CmdGoalError> {
        let current = self
            .current()?
            .ok_or_else(|| CmdGoalError::new("no current goal", "GOAL_NOT_FOUND"))?;
        if current.id != reference.id || current.revision != reference.revision {
            return Err(CmdGoalError::new(
                "stale goal revision",
                "GOAL_STALE_REVISION",
            ));
        }
        let phase = match current.phase {
            CmdPhase::Active => dsh_goal_goal::units::u039b::GoalPhase::Active,
            CmdPhase::Paused => dsh_goal_goal::units::u039b::GoalPhase::Paused,
            CmdPhase::Blocked => dsh_goal_goal::units::u039b::GoalPhase::Blocked,
            CmdPhase::Complete => dsh_goal_goal::units::u039b::GoalPhase::Complete,
        };
        let (_, rounds, created, updated) = self.fold()?;
        let snapshot = dsh_goal_goal::units::u039b::GoalSnapshot {
            id: current.id,
            revision: current.revision,
            objective: objective.trim().to_owned(),
            phase,
            blocked_reason: current.blocked_reason.map(|reason| {
                dsh_goal_goal::units::u039b::GoalBlockReason {
                    code: reason.code,
                    message: reason.message,
                }
            }),
            max_goal_rounds: current.max_goal_rounds,
        };
        let activation = self.activation();
        self.append_snapshot(
            "edit",
            snapshot,
            rounds,
            created,
            next_mutation_ms(updated),
            activation,
        )
    }

    fn pause(&mut self, reference: &CmdGoalRef) -> Result<CmdGoalView, CmdGoalError> {
        self.transition(
            reference,
            "pause",
            dsh_goal_goal::units::u039b::GoalPhase::Paused,
            CmdActivation::Disarmed,
        )
    }

    fn resume(&mut self, reference: &CmdGoalRef) -> Result<CmdGoalView, CmdGoalError> {
        self.transition(
            reference,
            "resume",
            dsh_goal_goal::units::u039b::GoalPhase::Active,
            CmdActivation::Armed,
        )
    }

    fn clear(&mut self, reference: &CmdGoalRef) -> Result<(), CmdGoalError> {
        let current = self
            .current()?
            .ok_or_else(|| CmdGoalError::new("no current goal", "GOAL_NOT_FOUND"))?;
        if current.id != reference.id || current.revision != reference.revision {
            return Err(CmdGoalError::new(
                "stale goal revision",
                "GOAL_STALE_REVISION",
            ));
        }
        let payload = json!({
            "kind":"goal/change",
            "version":1,
            "operation":"clear",
            "cleared":{"id":current.id,"revision":current.revision+1},
            "clearedAt":next_mutation_ms(self.fold()?.3) as u64,
        });
        self.agent
            .append_event("goal/change", payload)
            .map_err(|error| CmdGoalError::new(error.to_string(), "GOAL_APPEND_FAILED"))?;
        self.set_activation(CmdActivation::Disarmed);
        Ok(())
    }
}

struct CatalogCommandHandler {
    name: &'static str,
    context: Arc<NativeCommandHandlerContext>,
}

#[async_trait]
impl CommandHandler for CatalogCommandHandler {
    async fn invoke(
        &self,
        invocation: CommandInvocation,
    ) -> Result<CommandResult, Box<dyn std::error::Error + Send + Sync>> {
        match self.name {
            "export" => {
                if invocation.raw_input.trim().is_empty() {
                    Ok(CommandResult::Success {
                        text: Some(EXPORT_REQUESTED.to_owned()),
                        source_event_seq: None,
                    })
                } else {
                    Ok(CommandResult::Error {
                        text: EXPORT_ARGS_ERROR.to_owned(),
                    })
                }
            }
            "permission" => {
                let agent = self.context.agent(&invocation)?;
                let session = AgentPermissionSession {
                    agent: agent.clone(),
                };
                let previous_policy = current_approval_policy(&session);
                let notice_agent = agent.clone();
                let outcome = self
                    .context
                    .permission
                    .handle_permission_command(&session, &invocation.raw_input, |policy| {
                        if policy != previous_policy {
                            set_approval_policy(&session, policy);
                            let text = format!(
                                "The user changed the approval policy from \"{}\" to \"{}\".",
                                approval_notice_name(previous_policy),
                                approval_notice_name(policy)
                            );
                            let message = UserMessage::new_text(&text, "user-approval");
                            notice_agent
                                .inject(message)
                                .expect("approval notice is a valid user message");
                        }
                    })
                    .map_err(error_text)?;
                Ok(match outcome {
                    PermissionCommandOutcome::Success(text) => CommandResult::Success {
                        text: Some(text),
                        source_event_seq: None,
                    },
                    PermissionCommandOutcome::Error(text) => CommandResult::Error { text },
                })
            }
            "plan" => {
                let agent = self.context.agent(&invocation)?;
                let mut session = AgentPlanSession { agent };
                let attachments = invocation
                    .attachments
                    .iter()
                    .map(|attachment| serde_json::to_value(attachment).unwrap_or(Value::Null))
                    .collect::<Vec<_>>();
                let outcome = self
                    .context
                    .plan
                    .lock()
                    .expect("plan controller poisoned")
                    .handle_plan_command(&mut session, &invocation.raw_input, attachments)
                    .map_err(error_text)?;
                Ok(match outcome {
                    PlanCommandResult::Success { text } => CommandResult::Success {
                        text: Some(text),
                        source_event_seq: None,
                    },
                    PlanCommandResult::Error { text } => CommandResult::Error { text },
                })
            }
            "goal" => {
                let agent = self.context.agent(&invocation)?;
                let attachments = invocation
                    .attachments
                    .iter()
                    .map(|attachment| serde_json::to_value(attachment).unwrap_or(Value::Null))
                    .collect::<Vec<_>>();
                let mut domain = BackendGoalDomain {
                    agent: agent.clone(),
                    activation: self.context.goal_activation.clone(),
                };
                let input = dsh_goal_command_goal::units::u035b::CommandInvocation {
                    raw_input: invocation.raw_input.clone(),
                    attachments,
                };
                let mut followup_error = None;
                let outcome = dsh_goal_command_goal::units::u035b::execute_goal_command(
                    &mut domain,
                    &input,
                    &mut |message| {
                        if followup_error.is_none() {
                            let value = serde_json::to_value(message).unwrap_or(Value::Null);
                            followup_error = UserMessage::from_value(value)
                                .and_then(|message| agent.followup(message))
                                .err();
                        }
                    },
                )
                .map_err(error_text)?;
                if let Some(error) = followup_error {
                    return Err(error_text(error));
                }
                Ok(match outcome.kind {
                    dsh_goal_command_goal::units::u035b::CommandResultKind::Success => {
                        CommandResult::Success {
                            text: Some(outcome.text),
                            source_event_seq: None,
                        }
                    }
                    dsh_goal_command_goal::units::u035b::CommandResultKind::Error => {
                        CommandResult::Error { text: outcome.text }
                    }
                })
            }
            "feedback" => {
                let session_id = invocation
                    .agent
                    .session_id()
                    .unwrap_or_else(|| invocation.agent.scope_key().as_str().to_owned());
                match dsh_feedback_command_feedback::units::u004c::execute_feedback_command(
                    &invocation.raw_input,
                    &session_id,
                    "anonymous",
                ) {
                    dsh_feedback_command_feedback::units::u004c::FeedbackCommandResult::Error { text } => {
                        Ok(CommandResult::Error { text })
                    }
                    dsh_feedback_command_feedback::units::u004c::FeedbackCommandResult::Success { text, event } => {
                        let seq = invocation
                            .agent
                            .append_session_event("feedback", serde_json::to_value(event).unwrap_or(Value::Null))
                            .map_err(error_text)?;
                        Ok(CommandResult::Success {
                            text: Some(text),
                            source_event_seq: Some(seq),
                        })
                    }
                }
            }
            name => unsupported(name),
        }
    }
}

fn catalog_definition(
    definition_id: &'static str,
    name: &'static str,
    description: &str,
    input: Option<CommandInputDescriptor>,
    record_input: Option<bool>,
    context: Arc<NativeCommandHandlerContext>,
) -> CommandDefinition {
    CommandDefinition {
        definition_id: Some(CommandDefinitionId::new(definition_id)),
        name: name.to_owned(),
        description: description.to_owned(),
        input,
        record_input,
        handler: Arc::new(CatalogCommandHandler { name, context }),
    }
}

/// Register the oracle web composition's first-party slash-command catalog.
pub fn register_oracle_command_catalog(
    runtime: &Arc<CommandRuntime>,
    context: Arc<NativeCommandHandlerContext>,
) -> Result<Vec<InteractionCommandRegistration>, String> {
    let definitions = [
        catalog_definition(
            "@deepseek-ai/dsh-command-compact",
            "compact",
            "Compact older conversation history",
            None,
            None,
            context.clone(),
        ),
        catalog_definition(
            "@deepseek-ai/dsh-session-log-export",
            "export",
            "Download this Session log as a ZIP archive",
            None,
            None,
            context.clone(),
        ),
        catalog_definition(
            "@deepseek-ai/dsh-command-feedback",
            "feedback",
            "Record feedback about this session",
            Some(command_input("<text>", false)),
            Some(false),
            context.clone(),
        ),
        catalog_definition(
            "@deepseek-ai/dsh-command-goal",
            "goal",
            "Set or view the goal for a long-running task",
            Some(command_input(
                "[<objective>|clear|edit <objective>|pause|resume]",
                true,
            )),
            None,
            context.clone(),
        ),
        catalog_definition(
            "@deepseek-ai/dsh-permission-presets",
            "permission",
            "Switch the permission preset (sandbox mode + approval policy)",
            Some(command_input("<preset>", false)),
            None,
            context.clone(),
        ),
        catalog_definition(
            "@deepseek-ai/dsh-plan-mode",
            "plan",
            "Enter or leave plan mode",
            Some(command_input("[off|message]", true)),
            None,
            context,
        ),
    ];
    definitions
        .into_iter()
        .map(|definition| {
            runtime
                .register(definition, None)
                .map_err(|error| error.to_string())
        })
        .collect()
}
