use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_agent::{AgentLifecycleEdge, LiveAgentRegistry, UserMessage};
use dsh_core_scope::units::u041a::{PRESET_REGISTRATION_SCOPE_SERVICE, ScopeKey};
use dsh_goal_command_goal::units::u035b as command;
use dsh_goal_goal::units::u039b::{self as goal, rounds, runtime};
use dsh_interaction_commands::units::u007c as commands;
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::uuid;
use dsh_session_session_persistence::SessionPersistenceRuntime;
use dsh_session_session_projection::integration::SessionProjectionRuntime;

use super::{NativeFactory, Registry};

const NAME: &str = "@deepseek-ai/dsh-goal";

pub(super) fn register(registry: &mut Registry) {
    super::goal_tools::register(registry);
    registry.register_default(
        ROUND_PLUGIN,
        Arc::new(RoundFactory(
            ["agents", "sessionPersistenceRuntime", runtime::SERVICE].map(str::to_owned),
        )),
    );
    registry.register_default(
        NAME,
        Arc::new(GoalFactory(
            ["agents", "sessionProjectionRuntime"].map(str::to_owned),
        )),
    );
    registry.register_default(
        command::COMMAND_DEFINITION_ID,
        Arc::new(CommandFactory(
            ["agents", "commands", runtime::SERVICE].map(str::to_owned),
        )),
    );
}

fn required<T: Send + Sync + 'static>(ctx: &Context, key: &'static str) -> Result<Arc<T>> {
    ctx.get(key).ok_or_else(|| anyhow!("goal requires {key}"))
}

struct GoalFactory([String; 2]);

const ROUND_PLUGIN: &str = "@deepseek-ai/dsh-goal-round-driver";

struct RoundFactory([String; 3]);

impl NativeFactory for RoundFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(RoundPlugin))
    }
}

struct RoundPlugin;

#[async_trait]
impl Plugin for RoundPlugin {
    fn name(&self) -> &'static str {
        ROUND_PLUGIN
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let rounds = rounds::GoalRounds::install(
            required::<LiveAgentRegistry>(ctx, "agents")?,
            required::<runtime::GoalRuntime>(ctx, runtime::SERVICE)?,
            required::<SessionPersistenceRuntime>(ctx, "sessionPersistenceRuntime")?,
        );
        let dispose = rounds.clone();
        ctx.effect(move || async move {
            dispose.driver().shutdown().await;
        })?;
        ctx.provide(rounds::SERVICE, rounds)?;
        Ok(())
    }
}

impl NativeFactory for GoalFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let mut resolved = goal::GoalServiceConfig::default();
        if let Some(value) = config.get("defaultMaxGoalRounds") {
            let rounds = value
                .as_u64()
                .ok_or_else(|| anyhow!("defaultMaxGoalRounds must be a positive safe integer"))?;
            resolved.default_max_goal_rounds = goal::resolve_max_goal_rounds(rounds)?;
        }
        Ok(Arc::new(GoalPlugin(resolved)))
    }
}

struct GoalPlugin(goal::GoalServiceConfig);

#[async_trait]
impl Plugin for GoalPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let agents = required::<LiveAgentRegistry>(ctx, "agents")?;
        let projections = required::<SessionProjectionRuntime>(ctx, "sessionProjectionRuntime")?;
        let runtime = runtime::GoalRuntime::new(self.0, agents.clone(), projections)?;
        let weak = Arc::downgrade(&runtime);
        agents.observe_lifecycle(move |agent, edge| {
            if edge == AgentLifecycleEdge::Disposed
                && let Some(runtime) = weak.upgrade()
            {
                runtime.forget_agent(agent);
            }
        });
        ctx.provide(runtime::SERVICE, runtime)?;
        Ok(())
    }
}

struct CommandFactory([String; 3]);

impl NativeFactory for CommandFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(CommandPlugin))
    }
}

struct CommandPlugin;

#[async_trait]
impl Plugin for CommandPlugin {
    fn name(&self) -> &'static str {
        command::COMMAND_DEFINITION_ID
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let agents = required::<LiveAgentRegistry>(ctx, "agents")?;
        let commands = required::<commands::CommandRuntime>(ctx, "commands")?;
        let runtime = required::<runtime::GoalRuntime>(ctx, runtime::SERVICE)?;
        let scope = ctx
            .get::<ScopeKey>(PRESET_REGISTRATION_SCOPE_SERVICE)
            .map(|scope| commands::ScopeKey::preset(scope.id()));
        let spec = command::REGISTRATION;
        let handle = commands
            .register(
                commands::CommandDefinition {
                    definition_id: Some(commands::CommandDefinitionId::new(spec.definition_id)),
                    name: spec.name.to_owned(),
                    description: spec.description.to_owned(),
                    input: Some(commands::CommandInputDescriptor {
                        hint: spec.input_hint.to_owned(),
                        attachments: Some(spec.attachments),
                    }),
                    record_input: None,
                    handler: Arc::new(GoalCommand { agents, runtime }),
                },
                scope,
            )
            .map_err(|error| anyhow!("{error}"))?;
        ctx.effect(move || async move {
            drop(handle);
        })?;
        Ok(())
    }
}

struct GoalCommand {
    agents: Arc<LiveAgentRegistry>,
    runtime: Arc<runtime::GoalRuntime>,
}

#[async_trait]
impl commands::CommandHandler for GoalCommand {
    async fn invoke(
        &self,
        invocation: commands::CommandInvocation,
    ) -> Result<commands::CommandResult, Box<dyn std::error::Error + Send + Sync>> {
        let agent = self
            .agents
            .get(&invocation.agent.scope_key().as_str().into())
            .ok_or_else(|| anyhow!("goal command target is no longer live"))?;
        let attachments = invocation
            .attachments
            .iter()
            .map(serde_json::to_value)
            .collect::<serde_json::Result<Vec<_>>>()?;
        let request =
            command::CommandInvocation::new(invocation.raw_input).with_attachments(attachments);
        let mut followup = None;
        let result = self.runtime.with_agent(agent.clone(), |service, facade| {
            Ok(command::execute_goal_command(
                &mut CommandDomain { service, facade },
                &request,
                &mut |message| followup = Some(message),
            ))
        })??;
        if let Some(followup) = followup {
            agent.followup(UserMessage::from_value(json!({
                "id": uuid::Uuid::new_v4().to_string(), "role": "user",
                "content": followup.content, "source": {"kind": "user"},
            }))?)?;
        }
        Ok(match result.kind {
            command::CommandResultKind::Success => commands::CommandResult::Success {
                text: Some(result.text),
                source_event_seq: None,
            },
            command::CommandResultKind::Error => {
                commands::CommandResult::Error { text: result.text }
            }
        })
    }
}

struct CommandDomain<'a> {
    service: &'a goal::GoalService,
    facade: &'a Arc<dyn goal::GoalAgent>,
}

fn command_error(error: goal::GoalError) -> command::GoalError {
    command::GoalError::new(error.message, error.code)
}

fn reference(reference: &command::GoalRef) -> goal::GoalRef {
    goal::GoalRef {
        id: reference.id.clone(),
        revision: reference.revision,
    }
}

fn view(value: goal::GoalView) -> command::GoalView {
    let goal = value.snapshot;
    command::GoalView {
        id: goal.id,
        revision: goal.revision,
        objective: goal.objective,
        phase: match goal.phase {
            goal::GoalPhase::Active => command::GoalPhase::Active,
            goal::GoalPhase::Paused => command::GoalPhase::Paused,
            goal::GoalPhase::Blocked => command::GoalPhase::Blocked,
            goal::GoalPhase::Complete => command::GoalPhase::Complete,
        },
        activation: match value.activation {
            goal::GoalActivation::Armed => command::GoalActivation::Armed,
            goal::GoalActivation::Disarmed => command::GoalActivation::Disarmed,
        },
        rounds_started: value.rounds_started,
        max_goal_rounds: goal.max_goal_rounds,
        blocked_reason: goal.blocked_reason.map(|reason| command::BlockedReason {
            code: reason.code,
            message: reason.message,
        }),
    }
}

impl command::GoalDomain for CommandDomain<'_> {
    fn get(&mut self) -> Result<Option<command::GoalView>, command::GoalError> {
        self.service
            .get(self.facade)
            .map(|goal| goal.map(view))
            .map_err(command_error)
    }

    fn create(&mut self, objective: &str) -> Result<command::GoalView, command::GoalError> {
        self.service
            .create(
                self.facade,
                &goal::CreateGoalRequest {
                    objective: objective.into(),
                    max_goal_rounds: None,
                },
                runtime::now(),
                uuid::Uuid::new_v4().to_string(),
            )
            .map(view)
            .map_err(command_error)
    }

    fn edit(
        &mut self,
        target: &command::GoalRef,
        objective: &str,
    ) -> Result<command::GoalView, command::GoalError> {
        self.service
            .edit(
                self.facade,
                &reference(target),
                &goal::EditGoalRequest {
                    objective: Some(objective.into()),
                    max_goal_rounds: None,
                },
                runtime::now(),
            )
            .map(view)
            .map_err(command_error)
    }

    fn pause(
        &mut self,
        target: &command::GoalRef,
    ) -> Result<command::GoalView, command::GoalError> {
        self.service
            .pause(self.facade, &reference(target), runtime::now())
            .map(view)
            .map_err(command_error)
    }

    fn resume(
        &mut self,
        target: &command::GoalRef,
    ) -> Result<command::GoalView, command::GoalError> {
        self.service
            .resume(self.facade, &reference(target), runtime::now())
            .map(view)
            .map_err(command_error)
    }

    fn clear(&mut self, target: &command::GoalRef) -> Result<(), command::GoalError> {
        self.service
            .clear(self.facade, &reference(target), runtime::now())
            .map(|_| ())
            .map_err(command_error)
    }
}
