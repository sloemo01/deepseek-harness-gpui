use std::sync::Arc;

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

use super::user_questions::{Unanswered, ask};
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
    let Value::Object(fields) = serde_json::to_value(request).map_err(dsh_prelude::anyhow::Error::from)? else {
        unreachable!("plan review serializes to an object");
    };
    let value = ask(events, agents, agent, exec.signal(), fields).await.map_err(|unanswered| match unanswered {
        Unanswered::NoUser => anyhow!("user questions require the exact live root agent").into(),
        Unanswered::Aborted => anyhow!("question was aborted").into(),
        Unanswered::NoAnswerer => anyhow!("no user-questions answerer accepted the request").into(),
        Unanswered::Dismissed => plan::UserQuestionFailure::Cancelled,
        Unanswered::Failed(error) => dsh_prelude::anyhow::Error::from(error).into(),
    })?;
    Ok(serde_json::from_value(value).map_err(dsh_prelude::anyhow::Error::from)?)
}

const UNAVAILABLE: &str = "plan mode is unavailable for this Agent";

/// The service of the Agent's preset, or the shared one. This is the same
/// authority as the session controller's pre-step. A failed lookup or wrong
/// service type is not permission to write through another one.
pub(super) fn plan_service(
    services: &dsh_cordis::WeakServices,
    agent: &Agent,
) -> Result<Arc<PlanModeService>, &'static str> {
    let scoped = services
        .get::<dsh_preset_agent_preset_registry::units::u103b::Registry>("agentPresets")
        .map(|registry| registry.service_for_scope(agent.scope_key().id(), SERVICE))
        .transpose()
        .map_err(|_| UNAVAILABLE)?
        .flatten();
    match scoped {
        Some(owner) => owner.downcast::<PlanModeService>().map_err(|_| UNAVAILABLE),
        None => services.get::<PlanModeService>(SERVICE).ok_or(UNAVAILABLE),
    }
}

/// Resolve on each operation: a preset can be recomposed and an Agent can be
/// replaced without changing its session id. Never retain either past the call.
pub(super) struct PlanModeHandler(pub dsh_cordis::WeakServices);

#[async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for PlanModeHandler {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        let method = service.strip_prefix("planMode/")?;
        Some(self.answer(method, params).map_err(|message| {
            serde_json::json!({
                "code": plan::PlanModeErrorCode::StateUnavailable.as_str(),
                "message": message,
            })
            .to_string()
        }))
    }
}

impl PlanModeHandler {
    fn answer(&self, method: &str, params: &Value) -> Result<Value, &'static str> {
        const STALE: &str = "plan mode requires the exact live Agent";
        let selection = match method {
            "get" => None,
            "set" => Some(
                params["active"]
                    .as_bool()
                    .ok_or("plan mode requires a boolean selection")?,
            ),
            _ => return Err("unknown plan mode operation"),
        };
        let id = params["agentId"].as_str().ok_or(STALE)?;
        let scope = params["scopeKey"].as_str().ok_or(STALE)?;
        let agents = self.0.get::<LiveAgentRegistry>("agents").ok_or(STALE)?;
        let agent = agents
            .get(&SessionId::from(id))
            .filter(|agent| !agent.is_disposed() && agent.scope_key().id().to_string() == scope)
            .ok_or(STALE)?;
        let identity = agent.scope_key().id();
        let presets = self
            .0
            .get::<dsh_preset_agent_preset_registry::units::u103b::Registry>("agentPresets");
        if let Some(expected) = params.get("presetScope") {
            let expected = expected.as_u64().ok_or(UNAVAILABLE)?;
            if presets
                .as_ref()
                .and_then(|registry| registry.generation_key_for_scope(identity))
                != Some(expected)
            {
                return Err(UNAVAILABLE);
            }
        }
        let service = plan_service(&self.0, &agent)?;
        service.with_agent(&agent, |controller, session| {
            if agent.is_disposed() || controller.is_disposed() {
                return Err(UNAVAILABLE);
            }
            match selection {
                None => controller
                    .get(session)
                    .map(|state| serde_json::json!(state)),
                Some(active) => controller
                    .set(session, active)
                    .map(|result| serde_json::json!(result)),
            }
            .map_err(|_| UNAVAILABLE)
        })
    }
}

#[cfg(test)]
mod plan_bridge_tests {
    use super::*;
    use dsh_cordis::js_bridge::JsHostServiceHandler;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_prelude::serde_json::json;

    struct Fixture(Arc<LiveAgentRegistry>, Arc<PlanModeService>);

    #[async_trait]
    impl Plugin for Fixture {
        fn name(&self) -> &'static str {
            "plan-fixture"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("agents", self.0.clone())?;
            ctx.provide(SERVICE, self.1.clone())?;
            Ok(())
        }
    }

    #[tokio::test]
    async fn plan_bridge_uses_live_controller_and_refuses_wrong_scope() {
        let mut runtime = dsh_cordis::Runtime::new();
        let handler = PlanModeHandler(runtime.weak_services());
        let projections = SessionProjectionRuntime::new();
        let service = Arc::new(
            PlanModeService::new(
                plan::PlanModeConfig {
                    section: "Plan first".into(),
                },
                projections.clone(),
            )
            .unwrap(),
        );
        let id = SessionId::from("synthetic");
        let session = LiveSession::new(SessionHeader::new(id.clone(), 0), vec![]).unwrap();
        let _attached = projections.attach(&session);
        let agent = Agent::compose(session, AgentOptions::default()).unwrap();
        let agents = Arc::new(LiveAgentRegistry::default());
        agents.register(agent.clone()).unwrap();
        let target = json!({"agentId":"synthetic", "scopeKey":agent.scope_key().id().to_string()});
        let read = || handler.call_sync("planMode/get", &target).unwrap();
        assert!(read().is_err());
        runtime
            .mount(&Fixture(agents.clone(), service.clone()))
            .await
            .unwrap();
        assert_eq!(read().unwrap(), json!({"active":false}));
        assert!(handler.call_sync("elsewhere/get", &target).is_none());
        let set = |selection: Value| {
            let mut request = target.clone();
            request["active"] = selection;
            handler.call_sync("planMode/set", &request).unwrap()
        };
        for (field, value) in [("scopeKey", json!("stale")), ("presetScope", json!(27))] {
            let mut request = target.clone();
            request[field] = value;
            request["active"] = json!(true);
            assert!(
                handler
                    .call_sync("planMode/set", &request)
                    .unwrap()
                    .is_err()
            );
        }
        assert!(set(json!("true")).is_err());
        assert_eq!(set(json!(true)).unwrap(), "committed");
        assert_eq!(set(json!(true)).unwrap(), "noop");
        assert_eq!(read().unwrap(), json!({"active":true}));
        agent.append_event("turn/start", json!({"turn":1})).unwrap();
        assert_eq!(set(json!(false)).unwrap(), "queued");
        assert_eq!(read().unwrap(), json!({"active":true,"pending":false}));
        assert_eq!(set(json!(true)).unwrap(), "cancelled");
        agents.dispose(&id);
        assert!(read().is_err());
        runtime.shutdown().await;
    }
}
