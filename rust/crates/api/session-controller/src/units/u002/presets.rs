//! Production Agent-preset facade over the canonical preset registry.
//!
//! The API controller speaks in `AgentFacade` objects while the preset registry
//! owns exact generation retention. This adapter bridges those contracts with
//! immutable core-Agent scope keys and binds scope disposal to the live-Agent
//! lifecycle, so reused blank Sessions and forked children share the registry's
//! single retention ledger rather than a copied preset id.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use dsh_core::ids::SessionId as CoreSessionId;
use dsh_core_agent::units::u031b::AgentRuntimeStatus;
use dsh_core_agent::{Agent, AgentLifecycleEdge, LiveAgentRegistry};
use dsh_prelude::anyhow::anyhow;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};
use dsh_preset_agent_preset_registry::units::u103b::types::PresetCommitment;
use dsh_preset_agent_preset_registry::units::u103b::remote::AgentPresetAgentResolver;
use dsh_preset_agent_preset_registry::units::u103b::{
    AgentPresetRegistry, AgentPresetSelectionAgent, ExternalPresetScope,
};

use crate::units::u002::agent::{AgentFacade, AgentPresetRegistryFacade};
use dsh_core_scope::units::u041a::{DynamicScopeParentBinding, ScopeGraph, ScopeKey};

/// Fold the log, not just the turn count: historical turns without a
/// recorded preset do not fix a composition. An open turn always refuses.
fn selection_facts<'a>(
    mut preset: Option<String>,
    events: impl Iterator<Item = (&'a str, &'a Value)>,
) -> (bool, Option<String>) {
    let mut commitment = PresetCommitment::from_header(preset.as_deref());
    let mut running = false;
    for (kind, data) in events {
        commitment = commitment.after(kind);
        match kind {
            "turn/start" => running = true,
            "turn/end" => running = false,
            "agent-preset/selected" => {
                if let Some(id) = data["agentPreset"].as_str() {
                    preset = Some(id.to_owned());
                }
            }
            _ => {}
        }
    }
    (running || commitment == PresetCommitment::Started, preset)
}

fn facade_facts(agent: &Arc<dyn AgentFacade>) -> (bool, Option<String>) {
    selection_facts(
        agent.header().agent_preset,
        agent.events().iter().map(|event| (event.event_type.as_str(), &*event.data)),
    )
}

fn remote_message(
    error: dsh_preset_agent_preset_registry::units::u103b::types::AgentPresetRemoteError,
) -> String {
    format!("{}: {}", error.code.as_str(), error.message)
}

fn bind_tool_parent(
    presets: &Arc<AgentPresetRegistry>,
    scope_key: ScopeKey,
    tools: Option<&ScopeGraph>,
) -> Result<Option<DynamicScopeParentBinding>, String> {
    tools
        .map(|graph| {
            let presets = Arc::downgrade(presets);
            graph.bind_dynamic_scope_parent(
                scope_key,
                Arc::new(move || {
                    presets
                        .upgrade()?
                        .generation_key_for_scope(scope_key.id())
                        .map(ScopeKey::from_routing_id)
                }),
            )
        })
        .transpose()
        .map_err(|error| error.to_string())
}

/// Let an execution scope follow its agent preset, now or once one is bound:
/// its tools come from the preset's layer, and the binding ends with the owner.
pub fn open_preset_scope(
    presets: &Arc<AgentPresetRegistry>,
    scope_key: ScopeKey,
    tools: Option<&ScopeGraph>,
) -> Result<BoundPresetScope, String> {
    Ok(BoundPresetScope {
        _owner: presets.external_scope(scope_key.id()),
        _tool_parent: bind_tool_parent(presets, scope_key, tools)?,
    })
}

/// Bind a not-yet-published child execution scope to its agent preset the way
/// the TypeScript subagent manager composes a child: an explicit `requested`
/// preset is mounted independently, otherwise the child joins the parent's
/// exact retained revision. Returns the composed preset id (absent when the
/// parent is uncomposed) and the owner to retain for the child's lifetime.
pub async fn bind_child_preset_scope(
    presets: &Arc<AgentPresetRegistry>,
    requested: Option<&str>,
    parent_scope_key: u64,
    scope_key: ScopeKey,
    tools: Option<&ScopeGraph>,
) -> Result<(Option<String>, BoundPresetScope), String> {
    let owner = open_preset_scope(presets, scope_key, tools)?;
    let id = match requested {
        Some(requested) => Some(
            presets
                .bind_external(Some(requested), scope_key.id())
                .await
                .map_err(|error| error.to_string())?,
        ),
        None => presets
            .compose_from_external(scope_key.id(), parent_scope_key)
            .map_err(|error| error.to_string())?,
    };
    Ok((id, owner))
}

/// Live production facade used by `ApiSessionAgentController`.
///
/// Scope owners are keyed by Session id and removed on the core Agent's
/// disposed lifecycle edge. The map is therefore bounded by live Agents rather
/// than by all historical Sessions.
pub struct LiveAgentPresetRegistryFacade {
    presets: Arc<AgentPresetRegistry>,
    scopes: Mutex<HashMap<String, BoundPresetScope>>,
}

/// Lifetime owner of one execution scope's preset binding and tool-scope parent.
pub struct BoundPresetScope {
    _owner: ExternalPresetScope,
    _tool_parent: Option<DynamicScopeParentBinding>,
}

impl LiveAgentPresetRegistryFacade {
    pub fn new(presets: Arc<AgentPresetRegistry>, agents: &LiveAgentRegistry) -> Arc<Self> {
        let facade = Arc::new(Self {
            presets,
            scopes: Mutex::new(HashMap::new()),
        });
        let weak: Weak<Self> = Arc::downgrade(&facade);
        agents.observe_lifecycle(move |agent, edge| {
            if edge == AgentLifecycleEdge::Created {
                // Running is published before the driver commits turn/start.
                // Imported Sessions have no creation-time preset; record the
                // actual live composition once, never the roster default.
                if agent.header().agent_preset.is_none() {
                    let target = Arc::downgrade(agent);
                    let owner = weak.clone();
                    let recorded = std::sync::OnceLock::new();
                    agent.observe_status(move |status| {
                        if status != AgentRuntimeStatus::Running || recorded.get().is_some() {
                            return;
                        }
                        let (Some(agent), Some(owner)) = (target.upgrade(), owner.upgrade()) else {
                            return;
                        };
                        let Some(id) = owner.presets.composed_preset_for_scope(agent.scope_key().id()) else {
                            return;
                        };
                        if agent.events().iter().any(|event| event.kind == "agent-preset/selected")
                            || agent.append_event("agent-preset/selected", json!({"agentPreset": id})).is_ok()
                        {
                            let _ = recorded.set(());
                        }
                    });
                }
                return;
            }
            let Some(facade) = weak.upgrade() else {
                return;
            };
            let removed = facade
                .scopes
                .lock()
                .expect("agent preset scope map poisoned")
                .remove(agent.id().as_str());
            drop(removed);
        });
        facade
    }

    fn ensure_scope(&self, agent: &Arc<dyn AgentFacade>) -> Result<(), String> {
        let scope_key = agent.preset_scope_key().ok_or_else(|| {
            format!(
                "session \"{}\" has no composable agent-preset execution scope",
                agent.id()
            )
        })?;
        let mut scopes = self.scopes.lock().expect("agent preset scope map poisoned");
        scopes
            .entry(agent.id())
            .or_insert_with(|| BoundPresetScope {
                _owner: self.presets.external_scope(scope_key),
                _tool_parent: None,
            });
        Ok(())
    }

    /// Bind one not-yet-published execution scope and return its lifetime
    /// owner. The host adopts the owner only after Agent registration commits;
    /// dropping it on failure unwinds the temporary binding.
    pub(crate) async fn bind_unpublished_scope(
        &self,
        requested: Option<&str>,
        scope_key: ScopeKey,
        tools: Option<&ScopeGraph>,
    ) -> Result<(String, BoundPresetScope), String> {
        let owner = open_preset_scope(&self.presets, scope_key, tools)?;
        let id = self
            .presets
            .bind_external(requested, scope_key.id())
            .await
            .map_err(|error| error.to_string())?;
        Ok((id, owner))
    }

    /// Retain a successfully published Agent's scope owner until its disposed
    /// lifecycle edge. Reusing an id replaces the stale owner, which then
    /// unwinds only that older scope.
    pub(crate) fn adopt_scope(&self, session_id: &str, owner: BoundPresetScope) {
        let replaced = self
            .scopes
            .lock()
            .expect("agent preset scope map poisoned")
            .insert(session_id.to_owned(), owner);
        drop(replaced);
    }

    /// Join a child scope to its parent's exact retained revision. This is the
    /// inheritance primitive used by subagent/fork composition owners.
    pub fn compose_child_from_parent(
        &self,
        child_scope_key: u64,
        parent_scope_key: u64,
    ) -> Result<Option<String>, String> {
        self.presets
            .compose_from_external(child_scope_key, parent_scope_key)
            .map_err(|error| error.to_string())
    }

    /// Exact service lookup in the revision inherited by a scope.
    pub fn service_for_scope(
        &self,
        scope_key: u64,
        service: &str,
    ) -> Result<Option<Arc<dyn std::any::Any + Send + Sync>>, String> {
        self.presets
            .service_for_scope(scope_key, service)
            .map_err(|error| error.to_string())
    }
}

#[async_trait]
impl AgentPresetRegistryFacade for LiveAgentPresetRegistryFacade {
    async fn resolve(&self, requested: Option<&str>) -> Result<String, String> {
        let row = self
            .presets
            .resolve(requested)
            .await
            .map_err(|error| error.to_string())?;
        if let Some(broken) = row.broken {
            return Err(format!("Agent preset {} is unavailable: {broken}", row.id));
        }
        Ok(row.id)
    }

    async fn select(&self, agent: &Arc<dyn AgentFacade>, preset: &str) -> Result<(), String> {
        self.ensure_scope(agent)?;
        let scope_key = agent
            .preset_scope_key()
            .ok_or_else(|| "agent has no composable agent-preset execution scope".to_owned())?;
        let target = agent.clone();
        self.presets
            .select_with_facts(
                &agent.id(),
                scope_key,
                || facade_facts(agent),
                preset,
                move |kind, data| {
                    let target = target.clone();
                    async move {
                        target
                            .append_event(kind, data)
                            .await
                            .map_err(|error| anyhow!(error))
                    }
                },
            )
            .await
            .map(|_| ())
            .map_err(remote_message)
    }

    fn preset_for_session(&self, agent: &Arc<dyn AgentFacade>) -> Option<String> {
        facade_facts(agent).1
    }
}

/// Core-Agent selection surface used by `agentPresets/select`.
struct LiveSelectionAgent {
    agent: Arc<Agent>,
}

#[async_trait]
impl AgentPresetSelectionAgent for LiveSelectionAgent {
    fn session_id(&self) -> String {
        self.agent.id().as_str().to_owned()
    }

    fn scope_key(&self) -> u64 {
        self.agent.scope_key().id()
    }

    fn selection_facts(&self) -> (bool, Option<String>) {
        selection_facts(
            self.agent.header().agent_preset,
            self.agent.events().iter().map(|event| (event.kind.as_str(), &*event.data)),
        )
    }

    async fn append_event(&self, kind: &str, data: Value) -> dsh_prelude::anyhow::Result<()> {
        self.agent
            .append_event(kind, data)
            .map(|_| ())
            .map_err(|error| anyhow!(error.to_string()))
    }
}

/// Production resolver for the registry's `agents` lookup namespace. It only
/// resolves currently live ordinary Agents; cold or disposed identities do not
/// produce a selection authority.
pub struct LiveAgentPresetAgentResolver {
    agents: LiveAgentRegistry,
}

impl LiveAgentPresetAgentResolver {
    pub fn new(agents: LiveAgentRegistry) -> Self {
        Self { agents }
    }
}

#[async_trait]
impl AgentPresetAgentResolver for LiveAgentPresetAgentResolver {
    async fn agent(&self, session_id: &str) -> Option<Arc<dyn AgentPresetSelectionAgent>> {
        self.agents
            .get(&CoreSessionId::from(session_id))
            .map(|agent| {
                Arc::new(LiveSelectionAgent { agent }) as Arc<dyn AgentPresetSelectionAgent>
            })
    }
}

/// Construct the paired production adapter halves in one integration step:
/// the controller facade that binds new/resumed Agents, and the remote lookup
/// resolver used by `agentPresets/select`.
pub fn live_agent_preset_integration(
    presets: Arc<AgentPresetRegistry>,
    agents: &LiveAgentRegistry,
) -> (
    Arc<LiveAgentPresetRegistryFacade>,
    Arc<LiveAgentPresetAgentResolver>,
) {
    (
        LiveAgentPresetRegistryFacade::new(presets, agents),
        Arc::new(LiveAgentPresetAgentResolver::new(agents.clone())),
    )
}

/// Wire the complete production agent-preset seam into a Typert gateway in
/// one step: controller facade construction, exact activation binding through
/// [`LiveAgentHost`](crate::units::u002::live::LiveAgentHost), lookup
/// resolution, and `list`/`read`/`composed`/`select` endpoint registration.
///
/// The returned facade must also be passed to `LiveAgentHost::with_presets`
/// and `ApiSessionAgentController::new`; retaining it preserves scope cleanup
/// subscriptions for the host lifetime.
pub fn register_live_agent_preset_remote(
    dispatcher: &mut dsh_api_gateway::units::u001::gateway::TypertGatewayDispatcher,
    presets: Arc<AgentPresetRegistry>,
    agents: &LiveAgentRegistry,
) -> Arc<LiveAgentPresetRegistryFacade> {
    let (facade, resolver) = live_agent_preset_integration(presets.clone(), agents);
    dsh_preset_agent_preset_registry::units::u103b::register_remote_methods(
        dispatcher, presets, resolver,
    );
    facade
}

/// Bind the preset Remote to the same registry as the desktop Agent host. The
/// window's router answers the roster and document reads itself; plugins find
/// them here.
pub fn register_desktop_preset_actions(
    dispatcher: &mut dsh_api_gateway::units::u001::gateway::TypertGatewayDispatcher,
    presets: Arc<AgentPresetRegistry>,
    agents: &LiveAgentRegistry,
) {
    use dsh_preset_agent_preset_registry::units::u103b::{
        AgentPresetAgentLookup, registered_remote_methods,
    };
    dispatcher.providers.register_lookup(Arc::new(AgentPresetAgentLookup));
    let resolver = Arc::new(LiveAgentPresetAgentResolver::new(agents.clone()));
    for method in registered_remote_methods(presets, resolver) {
        dispatcher.register(method);
    }
}
