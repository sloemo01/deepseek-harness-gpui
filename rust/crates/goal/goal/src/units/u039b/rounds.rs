use std::sync::{Arc, OnceLock};

use dsh_core_agent::{
    Agent, AgentLifecycleEdge, InboxNotification, InboxTarget, LiveAgentRegistry, UserMessage,
};
use dsh_core_session::units::u023a::LiveSession;
pub use dsh_goal_goal_round_driver::units::u029b as driver;
use dsh_prelude::anyhow::{Result, ensure};
use dsh_prelude::async_trait;
use dsh_session_session_persistence::SessionPersistenceRuntime;
use serde_json::{from_value, to_value};

use super::{
    GoalAgent, GoalError, GoalOperation, GoalService,
    runtime::{GoalRuntime, now},
};

pub const SERVICE: &str = "goalRoundDriver";

tokio::task_local! {
    static TOOL_AGENT: usize;
}

pub fn in_goal_tool<T>(agent: &Arc<Agent>, run: impl FnOnce() -> T) -> T {
    TOOL_AGENT.sync_scope(Arc::as_ptr(agent) as usize, run)
}

pub struct GoalRounds(driver::GoalRoundDriver, Arc<Persistence>);

impl GoalRounds {
    pub fn install(
        agents: Arc<LiveAgentRegistry>,
        goals: Arc<GoalRuntime>,
        persistence: Arc<SessionPersistenceRuntime>,
    ) -> Arc<Self> {
        let persistence = Arc::new(Persistence {
            profile: persistence,
            host: OnceLock::new(),
        });
        let owner = Arc::new(Self(
            driver::apply(driver::DriverServices::new(
                Arc::new(Directory(agents.clone())),
                Arc::new(Domain {
                    agents: agents.clone(),
                    goals: goals.clone(),
                }),
                persistence.clone(),
                None,
                Arc::new(Logger),
            )),
            persistence,
        ));
        let weak = Arc::downgrade(&owner);
        agents.observe_lifecycle(move |agent, edge| {
            let Some(owner) = weak.upgrade() else { return };
            match edge {
                AgentLifecycleEdge::Created => owner.attach(agent.clone()),
                AgentLifecycleEdge::Disposed => owner.0.agent_disposed(&handle(agent.clone())),
            }
        });
        for agent in agents.list() {
            owner.attach(agent);
        }
        let weak = Arc::downgrade(&owner);
        goals.on_changed(move |id, change| {
            if let Some(owner) = weak.upgrade()
                && let Some(agent) = agents.get(&id.into())
            {
                let operation = match change.operation {
                    GoalOperation::Create => driver::GoalOperation::Create,
                    GoalOperation::Edit => driver::GoalOperation::Edit,
                    GoalOperation::Pause => driver::GoalOperation::Pause,
                    GoalOperation::Resume => driver::GoalOperation::Resume,
                    GoalOperation::Complete => driver::GoalOperation::Complete,
                    GoalOperation::Block => driver::GoalOperation::Block,
                    GoalOperation::Clear => driver::GoalOperation::Clear,
                };
                owner.0.goal_changed(
                    handle(agent),
                    driver::GoalChanged {
                        operation,
                        goal_ref: driver::GoalRef {
                            id: change.r#ref.id.clone(),
                            revision: change.r#ref.revision,
                        },
                    },
                );
            }
        });
        owner
    }

    fn attach(self: &Arc<Self>, agent: Arc<Agent>) {
        self.0.agent_created(handle(agent.clone()));
        let owner = Arc::downgrade(self);
        let target = Arc::downgrade(&agent);
        agent.observe_status(move |_| {
            if let (Some(owner), Some(agent)) = (owner.upgrade(), target.upgrade()) {
                let handle = handle(agent);
                owner.0.agent_status(handle.clone(), handle.status());
            }
        });
        let owner = Arc::downgrade(self);
        let target = Arc::downgrade(&agent);
        agent.observe_inbox(move |edge| {
            let (Some(owner), Some(agent)) = (owner.upgrade(), target.upgrade()) else {
                return;
            };
            let handle = handle(agent);
            let message = match &edge {
                InboxNotification::Inserted(message)
                | InboxNotification::Discarded(message)
                | InboxNotification::Claimed { message, .. } => message,
            };
            let Ok(message) = from_value(message.as_value().clone()) else {
                return;
            };
            match edge {
                InboxNotification::Inserted(_) => owner.0.inbox_inserted(handle, &message),
                InboxNotification::Claimed { .. } => owner.0.inbox_claimed(handle, &message),
                InboxNotification::Discarded(_) => owner.0.inbox_discarded(handle, &message),
            }
        });
        let owner = Arc::downgrade(self);
        let target = Arc::downgrade(&agent);
        agent.session().observe(Arc::new(move |event| {
            let (Some(owner), Some(agent)) = (owner.upgrade(), target.upgrade()) else {
                return;
            };
            let event = match event.kind.as_str() {
                "user/message" => {
                    let Some(id) = event.data["id"].as_str() else {
                        return;
                    };
                    driver::DriverSessionEvent::UserMessage {
                        message_id: id.to_owned(),
                    }
                }
                "turn/end" => {
                    let reason = &event.data["reason"];
                    use driver::{AbortReason, TurnEndReason};
                    let reason = match reason["kind"].as_str() {
                        Some("completed") => TurnEndReason::Completed,
                        Some("max-tokens") => TurnEndReason::MaxTokens,
                        Some("aborted") => {
                            TurnEndReason::Aborted(match reason["reason"]["kind"].as_str() {
                                Some("user") => AbortReason::User,
                                Some("parent") => AbortReason::Parent,
                                Some("disposed") => AbortReason::Disposed,
                                _ => AbortReason::Other,
                            })
                        }
                        Some("error") => {
                            owner.0.agent_error(handle(agent));
                            return;
                        }
                        _ => TurnEndReason::Other,
                    };
                    driver::DriverSessionEvent::TurnEnd { reason }
                }
                _ => return,
            };
            let agent = handle(agent);
            owner.0.session_event(agent.clone(), agent.session(), event);
        }));
    }

    pub fn driver(&self) -> &driver::GoalRoundDriver {
        &self.0
    }

    pub fn bind_host_persistence(&self, runtime: SessionPersistenceRuntime) -> Result<()> {
        self.1
            .host
            .set(runtime)
            .map_err(|_| dsh_prelude::anyhow::anyhow!("goal host persistence already bound"))
    }
}

pub fn handle(agent: Arc<Agent>) -> Arc<dyn driver::AgentHandle> {
    Arc::new(AgentHandle(agent))
}

struct AgentHandle(Arc<Agent>);
struct SessionHandle(LiveSession);

impl driver::SessionHandle for SessionHandle {
    fn id(&self) -> String {
        self.0.id().to_string()
    }
}

impl driver::AgentHandle for AgentHandle {
    fn id(&self) -> String {
        self.0.id().to_string()
    }
    fn lifecycle_key(&self) -> u64 {
        Arc::as_ptr(&self.0) as usize as u64
    }
    fn session(&self) -> Arc<dyn driver::SessionHandle> {
        Arc::new(SessionHandle(self.0.session()))
    }
    fn status(&self) -> driver::AgentRuntimeStatus {
        if self.0.active_turn().is_some() {
            driver::AgentRuntimeStatus::Running
        } else {
            driver::AgentRuntimeStatus::Idle
        }
    }
    fn followup(&self, message: driver::UserMessage) -> Result<()> {
        Ok(self
            .0
            .followup(UserMessage::from_value(to_value(message)?)?)?)
    }
    fn cancel(&self, cause: driver::CancelCause, options: driver::CancelOptions) -> Result<()> {
        use dsh_core_agent::CancelCause;
        let cause = match cause {
            driver::CancelCause::User => CancelCause::User,
            driver::CancelCause::Parent => CancelCause::Parent,
            driver::CancelCause::Disposed => CancelCause::Disposed,
        };
        Ok(self.0.cancel(cause, options.keep_inbox)?)
    }
    fn when_idle(&self) -> driver::BoxFuture<()> {
        let agent = self.0.clone();
        Box::pin(async move { agent.when_idle().await })
    }
    fn inbox_remove(&self, id: &str) -> Result<bool> {
        Ok(self.0.remove_inbox_message(id)?)
    }
    fn inbox_next_step_contains(&self, id: &str) -> bool {
        self.0
            .inbox_state()
            .next_step
            .iter()
            .any(|message| message.id() == id)
    }
    fn inbox_next_turn_contains(&self, id: &str) -> bool {
        self.0
            .inbox_state()
            .next_turn
            .iter()
            .any(|message| message.id() == id)
    }
    fn inbox_prepend_next_step(&self, message: driver::UserMessage) -> Result<()> {
        Ok(self.0.inbox_prepend(
            InboxTarget::NextStep,
            UserMessage::from_value(to_value(message)?)?,
        )?)
    }
}

fn resolve(
    agents: &LiveAgentRegistry,
    handle: &Arc<dyn driver::AgentHandle>,
) -> Option<Arc<Agent>> {
    agents.get(&handle.id().into()).filter(|agent| {
        !agent.is_disposed() && Arc::as_ptr(agent) as usize as u64 == handle.lifecycle_key()
    })
}

struct Directory(Arc<LiveAgentRegistry>);
impl driver::AgentDirectory for Directory {
    fn is_current(&self, agent: &Arc<dyn driver::AgentHandle>) -> bool {
        resolve(&self.0, agent).is_some()
    }
    fn current_initiator_is(&self, agent: &Arc<dyn driver::AgentHandle>) -> bool {
        TOOL_AGENT
            .try_with(|key| *key as u64 == agent.lifecycle_key())
            .unwrap_or(false)
    }
    fn list(&self) -> Vec<Arc<dyn driver::AgentHandle>> {
        self.0.list().into_iter().map(handle).collect()
    }
}

struct Domain {
    agents: Arc<LiveAgentRegistry>,
    goals: Arc<GoalRuntime>,
}
impl Domain {
    fn run<T>(
        &self,
        agent: &Arc<dyn driver::AgentHandle>,
        f: impl FnOnce(&GoalService, &Arc<dyn GoalAgent>) -> Result<T, GoalError>,
    ) -> Result<T> {
        let agent = resolve(&self.agents, agent)
            .ok_or_else(|| dsh_prelude::anyhow::anyhow!("goal round target is not live"))?;
        Ok(self.goals.with_agent(agent, f)?)
    }
}

fn reference(goal: &driver::GoalRef) -> super::GoalRef {
    super::GoalRef {
        id: goal.id.clone(),
        revision: goal.revision,
    }
}

impl driver::GoalService for Domain {
    fn get(&self, agent: &Arc<dyn driver::AgentHandle>) -> Result<Option<driver::GoalView>> {
        Ok(self
            .run(agent, |service, agent| service.get(agent))?
            .map(|view| driver::GoalView {
                id: view.snapshot.id,
                revision: view.snapshot.revision,
                objective: view.snapshot.objective,
                phase: match view.snapshot.phase {
                    super::GoalPhase::Active => driver::GoalPhase::Active,
                    super::GoalPhase::Paused => driver::GoalPhase::Paused,
                    super::GoalPhase::Blocked => driver::GoalPhase::Blocked,
                    super::GoalPhase::Complete => driver::GoalPhase::Complete,
                },
                blocked_reason: view.snapshot.blocked_reason.map(|reason| {
                    driver::GoalBlockReason {
                        code: reason.code,
                        message: reason.message,
                    }
                }),
                max_goal_rounds: view.snapshot.max_goal_rounds,
                rounds_started: view.rounds_started,
                created_at: view.created_at as u64,
                updated_at: view.updated_at as u64,
                activation: match view.activation {
                    super::GoalActivation::Armed => driver::GoalActivation::Armed,
                    super::GoalActivation::Disarmed => driver::GoalActivation::Disarmed,
                },
            }))
    }
    fn disarm(&self, agent: &Arc<dyn driver::AgentHandle>) -> Result<()> {
        self.run(agent, |service, agent| service.disarm(agent))?;
        Ok(())
    }
    fn pause(&self, agent: &Arc<dyn driver::AgentHandle>, goal: &driver::GoalRef) -> Result<()> {
        self.run(agent, |service, agent| {
            service.pause(agent, &reference(goal), now())
        })?;
        Ok(())
    }
    fn block(
        &self,
        agent: &Arc<dyn driver::AgentHandle>,
        goal: &driver::GoalRef,
        reason: driver::GoalBlockReason,
    ) -> Result<()> {
        let reason = super::GoalBlockReason {
            code: reason.code,
            message: reason.message,
        };
        self.run(agent, |service, agent| {
            service.block(agent, &reference(goal), &reason, now())
        })?;
        Ok(())
    }
}

struct Persistence {
    profile: Arc<SessionPersistenceRuntime>,
    host: OnceLock<SessionPersistenceRuntime>,
}
#[async_trait]
impl driver::SessionService for Persistence {
    async fn flush(&self, session: Arc<dyn driver::SessionHandle>) -> Result<()> {
        let runtime = self.host.get().unwrap_or(&self.profile);
        let session = runtime
            .sessions()
            .get(&session.id().into())
            .ok_or_else(|| dsh_prelude::anyhow::anyhow!("goal round session is not attached"))?;
        ensure!(
            runtime.flush_session(&session).await?,
            "goal round session has no persistence writer"
        );
        Ok(())
    }
}

struct Logger;
impl driver::DriverLogger for Logger {
    fn warn(&self, message: &str) {
        eprintln!("{message}");
    }
}
