use std::sync::Arc;

use dsh_api_gateway::units::u001::types::CancelToken;
use dsh_api_remotes::units::u010b::events::{
    AgentHandle, ForwardedWaterfallRequest, HostWaterfallError, WaterfallCall,
};
use dsh_cordis::{Context, EventPlane, Plugin, EVENT_PLANE_SERVICE_KEY};
use dsh_core::ids::SessionId;
use dsh_core_agent::{Agent, AgentLifecycleEdge, LiveAgentRegistry};
use dsh_core_scope::units::u041a::{ScopeKey, PRESET_REGISTRATION_SCOPE_SERVICE};
use dsh_core_system_prompt::units::u042a::SystemPrompt;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::{
    ContentBlock, HarnessError, ToolDefinition, ToolOutputDefinition, ToolRunContext, tool_args_error,
};
use dsh_interaction_commands::units::u007c as commands;
use dsh_plan_plan_mode::units::u032b::{self as plan, runtime::{PlanModeService, SERVICE}};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{self, Value};
use dsh_session_session_projection::integration::SessionProjectionRuntime;

use super::{NativeFactory, Registry};

const NAME: &str = "@deepseek-ai/dsh-plan-mode";

pub(super) fn register(registry: &mut Registry) {
    registry.register_default(NAME, Arc::new(Factory(
        ["tools", "systemPrompt", "sessionProjectionRuntime", "agents"].map(str::to_owned)
    )));
}

struct Factory([String; 4]);

impl NativeFactory for Factory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(PlanPlugin(plan::resolve_config_value(&config).map_err(dsh_prelude::anyhow::Error::msg)?)))
    }
}

struct PlanPlugin(plan::PlanModeConfig);

#[async_trait]
impl Plugin for PlanPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let agents = required::<LiveAgentRegistry>(ctx, "agents")?;
        let tools = required::<ToolRegistry>(ctx, "tools")?;
        let prompt = required::<SystemPrompt>(ctx, "systemPrompt")?;
        let service = Arc::new(PlanModeService::new(self.0.clone(),
            required::<SessionProjectionRuntime>(ctx, "sessionProjectionRuntime")?)?);
        let disposable = service.clone();
        ctx.effect(move || async move { disposable.dispose(); })?;
        ctx.provide(SERVICE, service.clone())?;
        let scope = ctx.get::<ScopeKey>(PRESET_REGISTRATION_SCOPE_SERVICE).as_deref().copied();

        let section = |policy| {
            let service = service.clone();
            let agents = agents.clone();
            Arc::new(move |context: &dsh_core_system_prompt::units::u042a::AssembleContext| {
                let Some(agent) = context.scope.and_then(|scope| agents.get_by_scope(scope)) else {
                    return Ok(String::new());
                };
                service.with_agent(&agent, |controller, session| {
                    if policy { controller.policy_text(Some(session)) } else { controller.status_text(Some(session)) }
                }).map_err(|error| error.to_string())
            })
        };
        plan::register_prompt_sections(ctx, &prompt, scope, section(true), section(false))?;
        let tool = tools.register_in_context(ctx, review_tool(
            service.clone(), agents.clone(), ctx.get(EVENT_PLANE_SERVICE_KEY)
        ))?;
        ctx.effect(move || async move { drop(tool); })?;
        let weak = Arc::downgrade(&service);
        agents.observe_lifecycle(move |agent, edge| {
            if edge == AgentLifecycleEdge::Disposed && let Some(service) = weak.upgrade() {
                service.forget_agent(agent);
            }
        });
        if let Some(commands) = ctx.get::<commands::CommandRuntime>("commands") {
            let spec = plan::PLAN_COMMAND_SPEC;
            let handle = commands.register(commands::CommandDefinition {
                definition_id: Some(commands::CommandDefinitionId::new(spec.definition_id)),
                name: spec.name.to_owned(),
                description: spec.description.to_owned(),
                input: Some(commands::CommandInputDescriptor {
                    hint: spec.input.hint.to_owned(), attachments: Some(spec.input.attachments),
                }),
                record_input: None,
                handler: Arc::new(PlanCommand { service, agents }),
            }, scope.map(|scope| commands::ScopeKey::preset(scope.id())))
                .map_err(|error| anyhow!("{error}"))?;
            ctx.effect(move || async move { drop(handle); })?;
        }
        Ok(())
    }
}

fn required<T: Send + Sync + 'static>(ctx: &Context, key: &'static str) -> Result<Arc<T>> {
    ctx.get(key).ok_or_else(|| anyhow!("plan-mode requires {key}"))
}

struct PlanCommand {
    service: Arc<PlanModeService>,
    agents: Arc<LiveAgentRegistry>,
}

#[async_trait]
impl commands::CommandHandler for PlanCommand {
    async fn invoke(&self, invocation: commands::CommandInvocation)
        -> Result<commands::CommandResult, Box<dyn std::error::Error + Send + Sync>> {
        let agent = self.agents.get(&SessionId::from(invocation.agent.scope_key().as_str()))
            .ok_or_else(|| anyhow!("plan command target is no longer live"))?;
        let attachments = invocation.attachments.iter().map(serde_json::to_value)
            .collect::<serde_json::Result<Vec<_>>>()?;
        let outcome = self.service.with_agent(&agent, |controller, session|
            controller.handle_plan_command(session, &invocation.raw_input, attachments))?;
        Ok(match outcome {
            plan::PlanCommandResult::Success { text } => commands::CommandResult::Success {
                text: Some(text), source_event_seq: None,
            },
            plan::PlanCommandResult::Error { text } => commands::CommandResult::Error { text },
        })
    }
}

fn review_tool(service: Arc<PlanModeService>, agents: Arc<LiveAgentRegistry>, events: Option<Arc<EventPlane>>) -> Arc<ToolDefinition> {
    let spec = plan::exit_plan_mode_tool_spec();
    Arc::new(ToolDefinition {
        name: spec.name.into(),
        description: spec.description.into(),
        parameters: spec.parameters.as_object().expect("object tool parameters").clone(),
        defer_loading: None,
        timeout_ms: None,
        output: ToolOutputDefinition {
            schema: spec.output_schema,
            render: Arc::new(|_, result| Ok(vec![ContentBlock::Text {
                text: plan::exit_plan_mode_rendered_output(result["approved"] == true).into(),
                extra: Default::default(),
            }])),
            presentation_meta: None,
        },
        execute: Arc::new(move |args, exec| {
            let (service, agents, events) = (service.clone(), agents.clone(), events.clone());
            Box::pin(async move {
                let args = serde_json::from_value(args).map_err(|error| tool_args_error(&[error.to_string()]))?;
                let agent = exec.agent.as_ref().ok_or_else(|| tool_failure(
                    plan::ExitPlanModeFailure::ToolContextUnavailable(format!("{} requires a calling agent", plan::EXIT_PLAN_MODE))
                ))?;
                let (key, request) = service.with_agent(agent, |controller, session| {
                    controller.begin_review(Some(session), &args, &exec.call_id)
                        .map(|request| (session.session_key(), request))
                }).map_err(tool_failure)?;
                let events = events.ok_or_else(|| tool_failure(plan::ExitPlanModeFailure::ToolContextUnavailable(
                    "no user-questions channel is available to review the plan; ask the user to switch the session mode instead".into()
                )))?;
                let answer = dispatch_review(&events, &agents, agent, &exec, request).await;
                let mut concluder = Concluder(&exec);
                let result = service.with_agent(agent, |controller, _| controller.finish_review(key, answer, &mut concluder))
                    .map_err(tool_failure)?;
                Ok(plan::exit_plan_mode_output_value(result))
            })
        }),
        project_content: None,
        finalize_content: None,
        is_concurrency_safe: None,
        present_call: None,
        present_result: None,
    })
}

struct Concluder<'a>(&'a ToolRunContext);

impl plan::TurnConcluder for Concluder<'_> {
    fn conclude_turn(&mut self) {
        self.0.conclude_turn();
    }
}

fn tool_failure(error: plan::ExitPlanModeFailure) -> HarnessError {
    if let plan::ExitPlanModeFailure::ToolArgs(violations) = &error {
        return tool_args_error(violations);
    }
    HarnessError {
        message: error.to_string(), code: error.error_code(),
        name: Some(error.error_name().to_owned()), reason: None,
    }
}

async fn dispatch_review(
    events: &EventPlane, agents: &LiveAgentRegistry, agent: &Arc<Agent>, exec: &ToolRunContext,
    request: plan::PlanReviewRequest,
) -> Result<plan::PlanReviewAnswers, plan::UserQuestionFailure> {
    if agent.is_subagent() || agent.is_disposed()
        || !agents.get(&agent.id()).is_some_and(|live| Arc::ptr_eq(&live, agent)) {
        return Err(anyhow!("user questions require the exact live root agent").into());
    }
    let Value::Object(fields) = serde_json::to_value(request).map_err(dsh_prelude::anyhow::Error::from)? else {
        unreachable!("plan review serializes to an object");
    };
    let lifetime = super::agent_plane_bridge::ToolEventLifetime(CancelToken::new());
    let subject = AgentHandle::new(agent.id().to_string(), lifetime.0.clone());
    let call = WaterfallCall {
        carrier_agent: Some(subject.clone()),
        request: ForwardedWaterfallRequest { fields, agent: Some(subject), signal: None },
    };
    let waterfall = events.shared_waterfall::<WaterfallCall, Result<Option<Value>, HostWaterfallError>>("user-questions/request");
    let signal = exec.signal();
    let value = dsh_prelude::tokio::select! {
        _ = signal.wait() => return Err(anyhow!("question was aborted").into()),
        result = waterfall.dispatch(call, |_| Box::pin(async { Ok(None) })) => match result {
            Ok(Some(value)) => value,
            Ok(None) => return Err(anyhow!("no user-questions answerer accepted the request").into()),
            Err(error) if error.code.as_deref() == Some("ASK_CANCELLED") => return Err(plan::UserQuestionFailure::Cancelled),
            Err(error) => return Err(dsh_prelude::anyhow::Error::from(error).into()),
        },
    };
    Ok(serde_json::from_value(value).map_err(dsh_prelude::anyhow::Error::from)?)
}
