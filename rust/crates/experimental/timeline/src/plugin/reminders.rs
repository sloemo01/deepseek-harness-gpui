//! Task-maintenance reminders and P0 notices.
//!
//! Port of `installReminders` in `packages/experimental/timeline/src/reminders.ts`.
//! Main-agent iterations are counted, not tool calls or report requests: each
//! committed `step/start` advances the counter, a successful `timeline_tasks`
//! result clears it, and the maintenance context asks for a checkpoint once the
//! configured iteration budget is spent.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsh_cordis::Context;
use dsh_cordis::events::EventPlane;
use dsh_core_agent::units::u031b::AgentRuntimeStatus;
use dsh_core_agent::{Agent, AgentLifecycleEdge, LiveAgentRegistry, UserMessage};
use dsh_core_system_prompt::units::u042a::{
    AssembleContext, ContributionText, PromptContext, SystemPrompt,
};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::{
    BoxFuture, HarnessError, ToolExecutionResult, ToolResultObserver, ToolRunContext,
};
use dsh_prelude::anyhow::{Result, anyhow};

use super::delegation::{OwnsAgent, is_worker};
use super::prompt::MAINTENANCE_ORDER;
use super::storage::{PRIORITY_EVENT, TimelineService};
use super::tools::TASKS_TOOL;

/// The maintenance context name (`systemPrompt.context` name in the oracle).
pub const MAINTENANCE_CONTEXT: &str = "timeline:maintenance";
/// Coalesce quick P0 edits before admitting one notice to the next step.
pub const PRIORITY_DEBOUNCE: Duration = Duration::from_millis(750);
/// Message source kind the oracle declares for the priority notice.
pub const PRIORITY_SOURCE: &str = "timeline-priority";
/// Reminder text shown once the iteration budget is spent.
pub const MAINTENANCE_TEXT: &str = "Task progress checkpoint: Save changes to the current goal’s \
     tree, or start one if this multi-step goal has none. Use timeline_pull when choosing the next task.";

/// Per-Session iteration counters.
pub struct Activity {
    counts: Mutex<std::collections::HashMap<String, u64>>,
    disposed: AtomicBool,
}

impl Default for Activity {
    fn default() -> Self {
        Self {
            counts: Mutex::new(std::collections::HashMap::new()),
            disposed: AtomicBool::new(false),
        }
    }
}

impl Activity {
    /// Advance one Session's iteration counter.
    pub fn bump(&self, session_id: &str) {
        let mut counts = self.counts.lock().expect("timeline activity poisoned");
        *counts.entry(session_id.to_owned()).or_insert(0) += 1;
    }

    /// Clear one Session's counter after a successful task update.
    pub fn reset(&self, session_id: &str) {
        self.counts
            .lock()
            .expect("timeline activity poisoned")
            .insert(session_id.to_owned(), 0);
    }

    /// Iterations since the last successful task update.
    pub fn stale(&self, session_id: &str) -> u64 {
        self.counts
            .lock()
            .expect("timeline activity poisoned")
            .get(session_id)
            .copied()
            .unwrap_or(0)
    }

    /// Drop one Session's counter.
    pub fn forget(&self, session_id: &str) {
        self.counts
            .lock()
            .expect("timeline activity poisoned")
            .remove(session_id);
    }
}

/// Count committed iterations for one agent's Session.
fn observe_steps(agent: &Agent, activity: Arc<Activity>) -> u64 {
    let own_id = agent.id().to_string();
    agent
        .session()
        .observe(Arc::new(move |event: &dsh_core::events::EventEnvelope| {
            if activity.disposed.load(Ordering::SeqCst) || event.kind != "step/start" {
                return;
            }
            activity.bump(&own_id);
        }))
}

/// Register the maintenance context, the iteration counter, and the priority notice.
pub fn register(
    ctx: &Context,
    service: Arc<TimelineService>,
    agents: LiveAgentRegistry,
    owns: Arc<dyn OwnsAgent>,
) -> Result<()> {
    let activity = Arc::new(Activity::default());
    if let Some(prompt) = ctx.get::<SystemPrompt>("systemPrompt") {
        let service = Arc::clone(&service);
        let agents_for_context = agents.clone();
        let owns_for_context = Arc::clone(&owns);
        let activity_for_context = Arc::clone(&activity);
        prompt
            .context(
                ctx,
                None,
                PromptContext {
                    name: MAINTENANCE_CONTEXT.to_owned(),
                    order: MAINTENANCE_ORDER,
                    text: ContributionText::Dynamic(Arc::new(move |assembly: &AssembleContext| {
                        let Some(agent) = assembly
                            .scope
                            .and_then(|scope| agents_for_context.get_by_scope(scope))
                        else {
                            return Ok(String::new());
                        };
                        if is_worker(&agent) || !owns_for_context.owns(&agent) {
                            return Ok(String::new());
                        }
                        if !service.available(&agent.session()) {
                            return Ok(String::new());
                        }
                        let stale = activity_for_context.stale(&agent.id().to_string());
                        Ok(
                            maintenance_text(stale, service.config().reminder_iterations)
                                .to_owned(),
                        )
                    })),
                    interpolate: Some(false),
                    required: Some(true),
                },
            )
            .map_err(|error| anyhow!("{error}"))?;
    }
    for agent in agents.list() {
        observe_steps(&agent, Arc::clone(&activity));
    }
    {
        let activity = Arc::clone(&activity);
        agents.observe_lifecycle(move |agent, edge| {
            if edge == AgentLifecycleEdge::Created {
                observe_steps(agent, Arc::clone(&activity));
            }
        });
    }
    if let Some(tools) = ctx.get::<ToolRegistry>("tools") {
        tools.add_result_observer(Arc::new(ResetObserver {
            activity: Arc::clone(&activity),
        }));
    }
    install_priority_notices(ctx, &service, &agents, &owns)?;
    {
        let activity = Arc::clone(&activity);
        ctx.effect(move || async move {
            activity.disposed.store(true, Ordering::SeqCst);
        })?;
    }
    Ok(())
}

/// Clear an agent's counter after a successful `timeline_tasks` call.
struct ResetObserver {
    activity: Arc<Activity>,
}

impl ToolResultObserver for ResetObserver {
    fn observe(
        &self,
        exec: &ToolRunContext,
        result: &ToolExecutionResult,
    ) -> BoxFuture<'static, Result<(), HarnessError>> {
        if exec.name == TASKS_TOOL
            && !result.is_error
            && let Some(agent) = &exec.agent
        {
            self.activity.reset(&agent.id().to_string());
        }
        Box::pin(async { Ok(()) })
    }
}

/// Coalesce P0 changes into one notice on the running agent's next step.
fn install_priority_notices(
    ctx: &Context,
    service: &Arc<TimelineService>,
    agents: &LiveAgentRegistry,
    owns: &Arc<dyn OwnsAgent>,
) -> Result<()> {
    let Some(events) = ctx.get::<EventPlane>(dsh_cordis::events::EVENT_PLANE_SERVICE_KEY) else {
        return Ok(());
    };
    let service = Arc::clone(service);
    let agents = agents.clone();
    let owns = Arc::clone(owns);
    events
        .event::<String>(PRIORITY_EVENT)
        .on(ctx, false, move |session_id: &String| {
            let candidates: Vec<Arc<Agent>> = agents
                .list()
                .into_iter()
                .filter(|agent| {
                    !is_worker(agent)
                        && agent.id().to_string() == *session_id
                        && agent.status() == AgentRuntimeStatus::Running
                        && owns.owns(agent)
                })
                .collect();
            for agent in candidates {
                let service = Arc::clone(&service);
                let session_id = session_id.clone();
                dsh_prelude::tokio::spawn(async move {
                    dsh_prelude::tokio::time::sleep(PRIORITY_DEBOUNCE).await;
                    if agent.status() != AgentRuntimeStatus::Running {
                        return;
                    }
                    let priorities = service.prioritized_rows(&session_id);
                    let text = format!(
                        "Timeline priority update: P0 changed. At the next safe checkpoint, prefer the highest-priority eligible work within the current goal.\nEligible prioritized tasks: {}",
                        serde_json::to_string(&priorities).unwrap_or_else(|_| "[]".to_owned())
                    );
                    if let Err(error) = agent.inject(UserMessage::new_text(&text, PRIORITY_SOURCE)) {
                        dsh_prelude::tracing::warn!("Timeline priority notice failed: {error}");
                    }
                });
            }
            Ok(())
        })
        .map_err(|error| anyhow!("{error}"))?;
    Ok(())
}

/// The maintenance checkpoint text for one iteration count.
pub fn maintenance_text(stale: u64, reminder_iterations: u64) -> &'static str {
    if stale >= reminder_iterations {
        MAINTENANCE_TEXT
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reminder_appears_only_after_the_budget() {
        assert_eq!(maintenance_text(0, 24), "");
        assert_eq!(maintenance_text(23, 24), "");
        assert_eq!(maintenance_text(24, 24), MAINTENANCE_TEXT);
        assert_eq!(maintenance_text(99, 24), MAINTENANCE_TEXT);
    }

    #[test]
    fn the_maintenance_text_is_the_oracle_text() {
        assert!(MAINTENANCE_TEXT.starts_with("Task progress checkpoint: Save changes"));
        assert!(MAINTENANCE_TEXT.contains("Use timeline_pull when choosing the next task."));
        assert_eq!(MAINTENANCE_CONTEXT, "timeline:maintenance");
        assert_eq!(MAINTENANCE_ORDER, 121);
        assert_eq!(PRIORITY_DEBOUNCE, Duration::from_millis(750));
    }

    #[test]
    fn counters_are_per_session_and_resettable() {
        let activity = Activity::default();
        activity.bump("a");
        activity.bump("a");
        activity.bump("b");
        assert_eq!(activity.stale("a"), 2);
        assert_eq!(activity.stale("b"), 1);
        activity.reset("a");
        assert_eq!(activity.stale("a"), 0);
        activity.forget("b");
        assert_eq!(activity.stale("b"), 0);
    }
}
