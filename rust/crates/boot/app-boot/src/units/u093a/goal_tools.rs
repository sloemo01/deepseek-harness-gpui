use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_agent::Agent;
use dsh_core_scope::units::u041a::{PRESET_REGISTRATION_SCOPE_SERVICE, ScopeKey};
use dsh_core_system_prompt::units::u042a::{PromptSection, SystemPrompt};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::{
    ContentBlock, HarnessError, ToolDefinition, ToolOutputDefinition,
};
use dsh_goal_goal::units::u039b::{
    self as goal,
    rounds::in_goal_tool,
    runtime::{GoalRuntime, SERVICE, now},
};
use dsh_goal_tool_goal::units::u037b as tool;
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{self, Value};
use dsh_prelude::uuid::Uuid;

use super::{NativeFactory, Registry};

const NAME: &str = "@deepseek-ai/dsh-tool-goal";

pub(super) fn register(registry: &mut Registry) {
    registry.register_default(
        NAME,
        Arc::new(Factory(
            ["tools", "systemPrompt", SERVICE].map(str::to_owned),
        )),
    );
}

struct Factory([String; 3]);

impl NativeFactory for Factory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(GoalTools(tool::resolve_config(
            tool::normalize_loader_config(&config)?,
        )?)))
    }
}

struct GoalTools(tool::ResolvedConfig);

#[async_trait]
impl Plugin for GoalTools {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let tools = ctx
            .get::<ToolRegistry>("tools")
            .ok_or_else(|| anyhow!("tool-goal requires tools"))?;
        let prompt = ctx
            .get::<SystemPrompt>("systemPrompt")
            .ok_or_else(|| anyhow!("tool-goal requires systemPrompt"))?;
        let runtime = ctx
            .get::<GoalRuntime>(SERVICE)
            .ok_or_else(|| anyhow!("tool-goal requires goals"))?;
        let scope = ctx
            .get::<ScopeKey>(PRESET_REGISTRATION_SCOPE_SERVICE)
            .as_deref()
            .copied();
        let contribution = tool::system_prompt_section(self.0);
        let mut section = PromptSection::static_text(
            contribution.name,
            i64::try_from(contribution.order)?,
            contribution.text,
        );
        section.retirement = Some(contribution.retirement);
        prompt.section(ctx, scope, section)?;
        for spec in tool::goal_tool_specs() {
            let runtime = runtime.clone();
            let config = self.0;
            let name = spec.name.clone();
            let handle = tools.register_in_context(
                ctx,
                Arc::new(ToolDefinition {
                    name: spec.name,
                    description: spec.description,
                    parameters: spec
                        .parameters
                        .as_object()
                        .expect("goal parameters object")
                        .clone(),
                    defer_loading: None,
                    timeout_ms: None,
                    output: ToolOutputDefinition {
                        schema: spec.output_schema,
                        render: Arc::new(|_, result| {
                            let value =
                                serde_json::from_value(result.clone()).map_err(|error| {
                                    HarnessError::harness(error.to_string(), "GOAL_OUTPUT_INVALID")
                                })?;
                            Ok(tool::render_goal_output(&value)
                                .into_iter()
                                .map(|block| {
                                    let tool::ContentBlock::Text { text } = block;
                                    ContentBlock::Text {
                                        text,
                                        extra: Default::default(),
                                    }
                                })
                                .collect())
                        }),
                        presentation_meta: None,
                    },
                    execute: Arc::new(move |args, exec| {
                        let (runtime, name) = (runtime.clone(), name.clone());
                        Box::pin(async move {
                            let agent = exec.agent.clone().ok_or_else(|| {
                                HarnessError::harness(
                                    "goal tools require a calling agent",
                                    tool::GOAL_TOOL_AGENT_REQUIRED,
                                )
                            })?;
                            let host = Arc::new(Host {
                                runtime,
                                turn: agent.active_turn(),
                                agent,
                            });
                            let handle = host.handle();
                            let mut context = tool::ToolRunContext::new(Some(handle));
                            let result = tool::GoalToolDispatcher::new(host, config)
                                .execute_named(&name, &args, &mut context)
                                .await
                                .map_err(|error| {
                                    HarnessError::harness(error.message, error.code)
                                })?;
                            let encoding_error = |error: serde_json::Error| {
                                HarnessError::harness(error.to_string(), "GOAL_OUTPUT_INVALID")
                            };
                            for message in result.additional_contexts {
                                let value =
                                    serde_json::to_value(message).map_err(encoding_error)?;
                                exec.defer_context(serde_json::from_value(value).map_err(
                                    |error| {
                                        HarnessError::harness(
                                            error.to_string(),
                                            "GOAL_CONTEXT_INVALID",
                                        )
                                    },
                                )?);
                            }
                            serde_json::to_value(result.value).map_err(encoding_error)
                        })
                    }),
                    project_content: None,
                    finalize_content: None,
                    is_concurrency_safe: None,
                    present_call: None,
                    present_result: None,
                }),
            )?;
            ctx.effect(move || async move {
                drop(handle);
            })?;
        }
        Ok(())
    }
}

struct Host {
    runtime: Arc<GoalRuntime>,
    agent: Arc<Agent>,
    turn: Option<u64>,
}

impl Host {
    fn handle(&self) -> tool::AgentHandle {
        tool::AgentHandle::new(
            self.agent.id().to_string(),
            self.agent.session().object_id().to_string(),
            if self.turn.is_some() {
                tool::AgentStatus::Running
            } else {
                tool::AgentStatus::Idle
            },
            self.agent
                .header()
                .origin
                .filter(|origin| *origin == dsh_core::session_header::SessionOrigin::Subagent)
                .map(|_| tool::SessionOrigin::Subagent),
            self.agent
                .events()
                .into_iter()
                .map(|event| tool::SessionEvent::new(event.seq.get(), event.kind, event.data.into()))
                .collect(),
        )
    }

    fn run<T>(
        &self,
        run: impl FnOnce(&goal::GoalService, &Arc<dyn goal::GoalAgent>) -> Result<T, goal::GoalError>,
    ) -> Result<T, tool::HarnessError> {
        in_goal_tool(&self.agent, || {
            self.runtime.with_agent(self.agent.clone(), run)
        })
        .map_err(|error| tool::HarnessError::new(error.message, error.code))
    }
}

impl tool::GoalAgentAuthority for Host {
    fn is_live_agent(&self, agent: &tool::AgentHandle) -> bool {
        agent.id == self.agent.id().as_str()
            && agent.instance_id == self.agent.session().object_id().to_string()
            && self.runtime.is_live(&self.agent)
    }

    fn is_current_initiator(&self, _: &tool::AgentHandle) -> bool {
        self.turn.is_some() && self.turn == self.agent.active_turn()
    }

    fn open_turn_start_seq(&self, agent: &tool::AgentHandle) -> Option<u64> {
        let turn = self.turn?;
        agent
            .events
            .iter()
            .rev()
            .find(|event| matches!(event.event_type.as_str(), "turn/start" | "turn/end"))
            .filter(|event| {
                event.event_type == "turn/start" && event.data["turn"].as_u64() == Some(turn)
            })
            .map(|event| event.seq)
    }
}

fn tool_view(view: goal::GoalView) -> tool::GoalView {
    let state = view.snapshot;
    tool::GoalView {
        id: state.id,
        revision: state.revision,
        objective: state.objective,
        phase: match state.phase {
            goal::GoalPhase::Active => tool::GoalPhase::Active,
            goal::GoalPhase::Paused => tool::GoalPhase::Paused,
            goal::GoalPhase::Blocked => tool::GoalPhase::Blocked,
            goal::GoalPhase::Complete => tool::GoalPhase::Complete,
        },
        blocked_reason: state.blocked_reason.map(|reason| tool::GoalBlockReason {
            code: reason.code,
            message: reason.message,
        }),
        max_goal_rounds: state.max_goal_rounds,
        rounds_started: view.rounds_started,
        created_at: view.created_at as u64,
        updated_at: view.updated_at as u64,
        activation: match view.activation {
            goal::GoalActivation::Armed => tool::GoalActivation::Armed,
            goal::GoalActivation::Disarmed => tool::GoalActivation::Disarmed,
        },
    }
}

fn goal_ref(reference: &tool::GoalRef) -> goal::GoalRef {
    goal::GoalRef {
        id: reference.id.clone(),
        revision: reference.revision,
    }
}

impl tool::GoalDomain for Host {
    fn get_goal(
        &self,
        _: &tool::AgentHandle,
    ) -> Result<Option<tool::GoalView>, tool::HarnessError> {
        self.run(|service, agent| service.get(agent))
            .map(|view| view.map(tool_view))
    }

    fn create_goal(
        &self,
        _: &tool::AgentHandle,
        request: tool::CreateGoalRequest,
    ) -> Result<tool::GoalView, tool::HarnessError> {
        let request = goal::CreateGoalRequest {
            objective: request.objective,
            max_goal_rounds: request.max_goal_rounds.map(|rounds| rounds as u64),
        };
        self.run(|service, agent| {
            service.create(agent, &request, now(), Uuid::new_v4().to_string())
        })
        .map(tool_view)
    }

    fn edit_goal(
        &self,
        _: &tool::AgentHandle,
        reference: &tool::GoalRef,
        request: tool::EditGoalRequest,
    ) -> Result<tool::GoalView, tool::HarnessError> {
        let request = goal::EditGoalRequest {
            objective: request.objective,
            max_goal_rounds: request.max_goal_rounds.map(|rounds| rounds as u64),
        };
        self.run(|service, agent| service.edit(agent, &goal_ref(reference), &request, now()))
            .map(tool_view)
    }

    fn pause_goal(
        &self,
        _: &tool::AgentHandle,
        reference: &tool::GoalRef,
    ) -> Result<tool::GoalView, tool::HarnessError> {
        self.run(|service, agent| service.pause(agent, &goal_ref(reference), now()))
            .map(tool_view)
    }

    fn resume_goal(
        &self,
        _: &tool::AgentHandle,
        reference: &tool::GoalRef,
    ) -> Result<tool::GoalView, tool::HarnessError> {
        self.run(|service, agent| service.resume(agent, &goal_ref(reference), now()))
            .map(tool_view)
    }

    fn complete_goal(
        &self,
        _: &tool::AgentHandle,
        reference: &tool::GoalRef,
    ) -> Result<tool::GoalView, tool::HarnessError> {
        self.run(|service, agent| service.complete(agent, &goal_ref(reference), now()))
            .map(tool_view)
    }

    fn block_goal(
        &self,
        _: &tool::AgentHandle,
        reference: &tool::GoalRef,
        reason: tool::GoalBlockReason,
    ) -> Result<tool::GoalView, tool::HarnessError> {
        let reason = goal::GoalBlockReason {
            code: reason.code,
            message: reason.message,
        };
        self.run(|service, agent| service.block(agent, &goal_ref(reference), &reason, now()))
            .map(tool_view)
    }
}
