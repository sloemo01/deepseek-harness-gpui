//! Planning prompt contributions and the Todo mask.
//!
//! Port of `installGuidance` in `packages/experimental/timeline/src/guidance.ts`.
//! The oracle registers one static section for the planning rules, one dynamic
//! runtime context for the turn-start plan, and hides `todo_write` from owned
//! sessions unless `allowTodo` is set.

use std::sync::Arc;

use dsh_cordis::Context;
use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_core_scope::units::u041a::ScopeKey;
use dsh_core_system_prompt::units::u042a::{
    AssembleContext, ContributionText, PromptContext, PromptSection, SystemPrompt,
};
use dsh_core_tools::units::u022a::{ToolConditionGuard, ToolRegistry};
use dsh_prelude::anyhow::{Result, anyhow};

use super::delegation::{self, OwnsAgent, is_worker};
use super::storage::TimelineService;
use crate::units::u057a::TimelineView;
use crate::units::u057a::guidance::{
    GuidanceStorage, planning_section_text, timeline_agent_context,
};

/// The planning-rules section (`systemPrompt.section` name in the oracle).
pub const PLANNING_SECTION: &str = "timeline:planning";
/// The turn-start plan context.
pub const STATE_CONTEXT: &str = "timeline:state";
/// Section and context placement, from the oracle's `order` values.
pub const PLANNING_ORDER: i64 = 120;
/// Turn-start plan context placement.
pub const STATE_ORDER: i64 = 120;
/// How many turns/iterations without a task update before the reminder text.
pub const MAINTENANCE_ORDER: i64 = 121;

/// The storage facade the guidance text needs.
struct GuidanceView {
    service: Arc<TimelineService>,
}

impl GuidanceStorage for GuidanceView {
    fn available(&self, session_id: &str) -> bool {
        self.service.available_id(session_id)
    }

    fn view(&self, session_id: &str) -> TimelineView {
        self.service.projected_view(session_id)
    }
}

/// The settings enums the domain lane's text builders declare.
fn language_pair(
    config: &crate::units::u053b::Config,
) -> (
    crate::units::u057a::policy::Language,
    crate::units::u057a::policy::OutputLanguage,
) {
    let language = serde_json::to_value(config.language).ok();
    let ui_language = serde_json::to_value(config.ui_language).ok();
    (
        language
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or(crate::units::u057a::policy::Language::Ui),
        ui_language
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or(crate::units::u057a::policy::OutputLanguage::En),
    )
}

fn session_id_of(agent: &Agent) -> String {
    agent.id().to_string()
}

/// Register the planning section, the turn-start context, and the Todo mask.
pub fn register(
    ctx: &Context,
    prompt: &Arc<SystemPrompt>,
    service: Arc<TimelineService>,
    agents: LiveAgentRegistry,
    owns: Arc<dyn OwnsAgent>,
) -> Result<()> {
    {
        let service = Arc::clone(&service);
        let agents = agents.clone();
        prompt
            .section(
                ctx,
                None,
                PromptSection {
                    name: PLANNING_SECTION.to_owned(),
                    order: PLANNING_ORDER,
                    text: ContributionText::Dynamic(Arc::new(move |assembly: &AssembleContext| {
                        let worker = assembly
                            .scope
                            .and_then(|scope| agents.get_by_scope(scope))
                            .is_some_and(|agent| is_worker(&agent));
                        let config = service.config();
                        let (language, ui_language) = language_pair(&config);
                        Ok(planning_section_text(language, ui_language, worker))
                    })),
                    interpolate: Some(false),
                    complete: None,
                    replacement: None,
                    retirement: None,
                },
            )
            .map_err(|error| anyhow!("{error}"))?;
    }
    {
        let service = Arc::clone(&service);
        let agents = agents.clone();
        prompt
            .context(
                ctx,
                None,
                PromptContext {
                    name: STATE_CONTEXT.to_owned(),
                    order: STATE_ORDER,
                    text: ContributionText::Dynamic(Arc::new(move |assembly: &AssembleContext| {
                        let Some(agent) =
                            assembly.scope.and_then(|scope| agents.get_by_scope(scope))
                        else {
                            return Ok(String::new());
                        };
                        let view = GuidanceView {
                            service: Arc::clone(&service),
                        };
                        Ok(timeline_agent_context(
                            &view,
                            &session_id_of(&agent),
                            is_worker(&agent),
                            || delegation_context(&service, &agent),
                        ))
                    })),
                    interpolate: Some(false),
                    required: Some(true),
                },
            )
            .map_err(|error| anyhow!("{error}"))?;
    }
    install_todo_mask(ctx, &service, &agents, owns)
}

/// The oracle's `delegationContext`, resolved against the live registry.
fn delegation_context(service: &Arc<TimelineService>, agent: &Arc<Agent>) -> String {
    let sessions = service.sessions_handle();
    delegation::delegation_context(&sessions, service, agent)
}

/// Hide `Todo` from owned sessions unless `allowTodo` is set.
///
/// The oracle masks the tool inside each owned agent's scope and guards stale
/// calls. The native registry has one availability predicate per tool name,
/// which yields the same visibility for the single installation a profile has.
pub fn install_todo_mask(
    ctx: &Context,
    service: &Arc<TimelineService>,
    agents: &LiveAgentRegistry,
    owns: Arc<dyn OwnsAgent>,
) -> Result<()> {
    let tools = ctx
        .get::<ToolRegistry>("tools")
        .ok_or_else(|| anyhow!("timeline: missing required service tools"))?;
    let guard = todo_mask(&tools, service, agents.clone(), owns);
    ctx.effect(move || async move {
        drop(guard);
    })?;
    Ok(())
}

fn todo_mask(
    tools: &Arc<ToolRegistry>,
    service: &Arc<TimelineService>,
    agents: LiveAgentRegistry,
    owns: Arc<dyn OwnsAgent>,
) -> ToolConditionGuard {
    let tools_for_condition = Arc::clone(tools);
    let service_for_condition = Arc::clone(service);
    let _ = agents;
    tools.register_condition("todo_write", move |agent: &Agent| {
        if service_for_condition.config().allow_todo || !owns.owns(agent) {
            return true;
        }
        if !service_for_condition.available(&agent.session()) {
            return true;
        }
        if tools_for_condition
            .get("todo_write", Some(agent.scope_key()))
            .is_none()
        {
            return true;
        }
        // A worker reports to its parent; the manager owns the shared tree.
        !is_worker(agent)
    })
}

/// Scope of an assembled agent, for the sections above.
pub fn assembly_scope(assembly: &AssembleContext) -> Option<ScopeKey> {
    assembly.scope
}

#[cfg(test)]
mod tests {
    use crate::units::u053b::OutputLanguage;
    use crate::units::u057a::guidance::{INSTRUCTIONS, WORKER_INSTRUCTIONS};

    use super::*;

    #[test]
    fn planning_text_matches_the_oracle_sections() {
        use crate::units::u057a::policy::{Language, OutputLanguage};
        // Following the chat sets no language requirement; every fixed or app
        // language appends the task-only rule.
        assert_eq!(
            planning_section_text(Language::Chat, OutputLanguage::En, false),
            INSTRUCTIONS
        );
        let ui = planning_section_text(Language::Ui, OutputLanguage::En, false);
        assert!(ui.starts_with(INSTRUCTIONS));
        assert!(ui.contains("For Timeline task-tree content only"));
        assert_eq!(
            planning_section_text(Language::Chat, OutputLanguage::En, true),
            WORKER_INSTRUCTIONS
        );
    }

    #[test]
    fn settings_languages_convert_into_the_domain_lane() {
        let (language, ui) = language_pair(&crate::units::u053b::Config::default());
        assert_eq!(language, crate::units::u057a::policy::Language::Ui);
        assert_eq!(ui, crate::units::u057a::policy::OutputLanguage::En);
    }

    #[test]
    fn placements_match_the_oracle_orders() {
        assert_eq!(PLANNING_ORDER, 120);
        assert_eq!(STATE_ORDER, 120);
        assert_eq!(MAINTENANCE_ORDER, 121);
        assert_eq!(PLANNING_SECTION, "timeline:planning");
        assert_eq!(STATE_CONTEXT, "timeline:state");
    }
}
