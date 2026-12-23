//! Worker ownership and delegated-planning masks.
//!
//! Port of `packages/experimental/timeline/src/delegation.ts`. Session ancestry
//! alone also describes user forks, so only `origin === 'subagent'` marks
//! delegated work. The oracle hides the five planning tools from an owned
//! worker's scope and rejects stale or agent-local overrides through
//! `tools.guard`; the native registry expresses both through per-tool
//! availability conditions on the same definitions.

use std::sync::Arc;

use dsh_cordis::Context;
use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_core_session::units::u023a::SessionStore;
use dsh_core_tools::units::u022a::{ToolConditionGuard, ToolRegistry};
use dsh_core_tools::units::u022b::ToolDefinition;
use dsh_prelude::anyhow::Result;

use super::storage::TimelineService;
use super::tools::{PLANNING_TOOLS, TREE_TOOL};

/// Rejection text the oracle attaches to a stale worker planning call.
pub const WORKER_GUARD_REASON: &str = "The delegating agent owns the shared task tree. Report \
     assigned IDs, progress, blockers, and results to your parent instead.";

/// The Timeline installation that owns an agent's planning tools.
pub trait OwnsAgent: Send + Sync {
    /// Whether this installation's planning tools serve this agent.
    fn owns(&self, agent: &Agent) -> bool;
}

/// Whether the agent is a delegated worker.
pub fn is_worker(agent: &Agent) -> bool {
    agent.is_subagent()
        || agent.session().header().origin
            == Some(dsh_core::session_header::SessionOrigin::Subagent)
}

/// Compare tool identity so an enclosing installation cannot also manage a scoped agent.
///
/// The definition this row registered at the root scope is the identity; the
/// nearest visible definition for the agent's scope chain must be that exact
/// allocation. A worker's own scope hides the planning tools, so the chain is
/// walked parent-ward, exactly as the oracle's loop does.
pub fn planning_owner(tools: Arc<ToolRegistry>) -> Arc<dyn OwnsAgent> {
    Arc::new(PlanningOwner {
        ours: tools.get(TREE_TOOL, None),
        tools,
    })
}

/// Identity comparison against the definition this row registered.
struct PlanningOwner {
    ours: Option<Arc<ToolDefinition>>,
    tools: Arc<ToolRegistry>,
}

impl OwnsAgent for PlanningOwner {
    fn owns(&self, agent: &Agent) -> bool {
        let Some(ours) = &self.ours else {
            return false;
        };
        let graph = self.tools.scope_graph();
        let mut scope = Some(agent.scope_key());
        loop {
            if let Some(visible) = self.tools.get(TREE_TOOL, scope) {
                return Arc::ptr_eq(&visible, ours);
            }
            match scope {
                Some(key) => scope = graph.scope_parent_of(key),
                None => return false,
            }
        }
    }
}

/// Guidance for a delegated worker: loaded ancestry only, never a capability.
pub fn delegation_context(
    sessions: &SessionStore,
    service: &TimelineService,
    agent: &Agent,
) -> String {
    let session = agent.session();
    let header = session.header();
    let Some(parent) = header.parent_session else {
        return "Report assigned work to the delegating agent.".to_owned();
    };
    let mut seen = vec![session.id()];
    let mut owner = sessions.get(&parent);
    while owner
        .as_ref()
        .is_some_and(|owner| owner.header().origin == Some(dsh_core::session_header::SessionOrigin::Subagent))
    {
        let current = owner.expect("checked above");
        if seen.contains(&current.id()) {
            return format!("Report assigned work to parent {parent}.");
        }
        seen.push(current.id());
        let next = current.header().parent_session;
        owner = next.as_ref().and_then(|next| sessions.get(next));
    }
    let view = owner.as_ref().and_then(|owner| {
        service
            .available(owner)
            .then(|| service.state_of(owner).view)
    });
    let tree = view.as_ref().and_then(|view| {
        view.active_tree_id
            .as_ref()
            .and_then(|active| view.trees.iter().find(|tree| tree.id == *active))
    });
    let owner_text = owner
        .as_ref()
        .map(|owner| format!("; plan owner {}", owner.id()))
        .unwrap_or_default();
    let tree_text = tree
        .map(|tree| {
            format!(
                "; current tree {}: {}",
                tree.id,
                serde_json::to_string(&tree.title).unwrap_or_else(|_| tree.title.clone())
            )
        })
        .unwrap_or_default();
    format!(
        "Timeline delegation: parent {parent}{owner_text}{tree_text}. These are references, not assignments. Use the tree/task IDs in the latest assignment message; report missing IDs to the parent."
    )
}

/// Register the delegated-planning masks for every owned worker.
pub fn register(ctx: &Context, tools: &Arc<ToolRegistry>, owns: Arc<dyn OwnsAgent>) -> Result<()> {
    let mut guards: Vec<ToolConditionGuard> = Vec::new();
    for name in PLANNING_TOOLS {
        let owns = Arc::clone(&owns);
        guards.push(tools.register_condition(name, move |agent: &Agent| {
            !(is_worker(agent) && owns.owns(agent))
        }));
    }
    ctx.effect(move || async move {
        drop(guards);
    })?;
    Ok(())
}

/// Live agents this installation owns, for the guidance and reminder passes.
pub fn owned_agents(agents: &LiveAgentRegistry, owns: &dyn OwnsAgent) -> Vec<Arc<Agent>> {
    agents
        .list()
        .into_iter()
        .filter(|agent| owns.owns(agent))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_guard_reason_is_the_oracle_text() {
        assert!(WORKER_GUARD_REASON.starts_with("The delegating agent owns the shared task tree."));
        assert!(WORKER_GUARD_REASON.ends_with("instead."));
    }

    #[test]
    fn every_planning_tool_is_masked() {
        assert_eq!(PLANNING_TOOLS.len(), 5);
        assert!(PLANNING_TOOLS.contains(&"timeline_tasks"));
    }
}
