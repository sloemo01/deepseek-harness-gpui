use super::subagent_service::NativeSubagentService;
use dsh_account_deepseek_auth::units::u004a::DeepSeekAuth;
use dsh_api_gateway::units::u001::types::CancelToken;
use dsh_api_remotes::units::u010b::events::{
    AgentHandle, ForwardedWaterfallRequest, HostWaterfallError, WaterfallCall,
};
use dsh_cordis::js_bridge::NodeJsBridge;
use dsh_core_agent::LiveAgentRegistry;
use dsh_core_system_prompt::units::u042a::render::SANDBOX_POLICY_CONTEXT_ORDER;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_credentials_credentials::units::u007a::{
    CredentialKey, CredentialProvider, CredentialRecord, CredentialRef,
};
use dsh_interaction_user_approval::units::u009c::{ApprovalAgent, ApprovalService};
use dsh_llm_llm_pi_ai::units::u084a::auth::HarnessCredentialService;
use dsh_prelude::tokio;
use dsh_prelude::serde_json::{Value, json};
use dsh_sandbox_sandbox_policy::units::u106c::service::{
    ComposedSandboxPolicy, SandboxPolicyService,
};
use std::sync::Arc;

/// Mirrorable facts for one live agent. `parentSessionId`/`cwd` are the
/// session-header facts plugin code reads synchronously in the oracle.
pub fn agent_facts(agent: &Arc<dsh_core_agent::Agent>) -> dsh_prelude::serde_json::Value {
    let header = agent.header();
    dsh_prelude::serde_json::json!({
        "id": agent.id().to_string(),
        "scopeKey": agent.scope_key().id().to_string(),
        "parentSessionId": header.parent_session.map(|id| id.to_string()),
        "delegationDepth": header.delegation_depth,
        "cwd": header.cwd,
        "isSubagent": agent.is_subagent(),
    })
}

/// Pending-queue facts for `agents/inbox`: both lanes after a change, plus the
/// message whose insertion raises the oracle's `agent/inbox/inserted`.
pub(super) fn inbox_facts(
    agent: &dsh_core_agent::Agent,
    inserted: Option<&dsh_core_agent::UserMessage>,
) -> dsh_prelude::serde_json::Value {
    let state = agent.inbox_state();
    let lane = |messages: &[dsh_core_agent::UserMessage]| {
        messages
            .iter()
            .map(|message| message.as_value().clone())
            .collect::<Vec<_>>()
    };
    dsh_prelude::serde_json::json!({
        "agentId": agent.id().to_string(),
        "nextStep": lane(&state.next_step),
        "nextTurn": lane(&state.next_turn),
        "inserted": inserted.map(|message| message.as_value().clone()),
    })
}

/// Mirror one live agent's inbox changes into the worker so bridged plugins
/// read `agent.inbox` and receive `agent/inbox/inserted` outside pre-steps.
fn observe_agent_inbox(node_bridge: &Arc<NodeJsBridge>, agent: &Arc<dsh_core_agent::Agent>) {
    let bridge = node_bridge.clone();
    let weak = Arc::downgrade(agent);
    agent.observe_inbox(move |notification| {
        let Some(agent) = weak.upgrade() else {
            return;
        };
        let inserted = match &notification {
            dsh_core_agent::InboxNotification::Inserted(message) => Some(message.clone()),
            _ => None,
        };
        let facts = inbox_facts(&agent, inserted.as_ref());
        let bridge = bridge.clone();
        tokio::spawn(async move {
            bridge.push_event("agents/inbox", facts).await;
        });
    });
}

fn agent_roster_facts(registry: &LiveAgentRegistry) -> Vec<dsh_prelude::serde_json::Value> {
    registry.list().iter().map(agent_facts).collect()
}

/// Native owner of the worker's agent-plane and subagent-plane projection
/// operations. Every operation re-resolves exact live identity facts against
/// the canonical registries, so a serialized worker reference carries
/// authority only while the oracle's exact-live rule would.
struct JsAgentPlaneServiceHandler {
    agents: LiveAgentRegistry,
    subagents: Arc<NativeSubagentService>,
    credentials: Option<Arc<HarnessCredentialService>>,
    deepseek_auth: Option<Arc<DeepSeekAuth>>,
    sandbox_policy: Option<Arc<SandboxPolicyService>>,
    approval: Option<Arc<ApprovalService>>,
}

pub(super) fn sandbox_policy_facts(
    policy: ComposedSandboxPolicy,
) -> dsh_prelude::serde_json::Value {
    dsh_prelude::serde_json::json!({
        "mode": policy.mode.as_str(),
        "workspaceRoot": policy.workspace_root,
        "additionalWritableRoots": policy.additional_writable_roots,
        "sessionId": policy.session_id,
    })
}

fn param_str<'a>(params: &'a dsh_prelude::serde_json::Value, key: &str) -> Option<&'a str> {
    params
        .get(key)
        .and_then(dsh_prelude::serde_json::Value::as_str)
}

impl JsAgentPlaneServiceHandler {
    fn exact_live_agent(
        &self,
        id: &str,
        scope: Option<&str>,
    ) -> Result<Arc<dsh_core_agent::Agent>, String> {
        self.agents
            .get(&dsh_core::ids::SessionId::from(id.to_owned()))
            .filter(|agent| {
                !agent.is_disposed() && scope == Some(agent.scope_key().id().to_string().as_str())
            })
            .ok_or_else(|| "permission policy requires the exact live agent".to_owned())
    }
}

#[dsh_prelude::async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for JsAgentPlaneServiceHandler {
    async fn call(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::{Value, json};
        if service == "mirror/snapshot" {
            return Ok(Some(json!({
                "agents": agent_roster_facts(&self.agents),
                "subagents": self.subagents.mirror_snapshot(),
            })));
        }
        if service.strip_prefix("credentials/").is_some() {
            return self.call_credentials(service, params).await;
        }
        if let Some(method) = service.strip_prefix("deepseekAuth/") {
            return match &self.deepseek_auth {
                Some(auth) => super::deepseek_auth_bridge::call(auth, method, params).await,
                None => Ok(None),
            };
        }
        if service == "sandboxPolicy/toolSnapshot" {
            let Some(policy) = &self.sandbox_policy else {
                return Ok(None);
            };
            let agent = match param_str(&params, "agentId") {
                Some(id) => Some(self.exact_live_agent(id, param_str(&params, "scopeKey"))?),
                None => None,
            };
            return Ok(Some(sandbox_policy_facts(
                policy.resolve(agent.as_ref(), None)?,
            )));
        }
        if service == "permissions/runtimeContexts" {
            let id = param_str(&params, "agentId").ok_or("missing live agent id")?;
            let agent = self.exact_live_agent(id, param_str(&params, "scopeKey"))?;
            let mut entries = Vec::new();
            if let Some(policy) = &self.sandbox_policy {
                entries.push(json!({
                    "name": "sandbox:policy",
                    "order": SANDBOX_POLICY_CONTEXT_ORDER,
                    "text": super::sandbox_factories::render_policy_context(&policy.resolve(Some(&agent), None)?),
                    "interpolate": false,
                }));
            }
            if let Some(approval) = &self.approval {
                let agent: Arc<dyn ApprovalAgent> = agent;
                let context = approval.system_prompt_context(Some(&agent));
                entries.push(json!({
                    "name": context.name,
                    "order": context.order,
                    "text": context.text,
                    "interpolate": false,
                }));
            }
            return Ok(Some(Value::Array(entries)));
        }
        let Some(method) = service.strip_prefix("subagents/") else {
            return self.call_agents(service, params).await;
        };
        let result: Value = match method {
            "startActivation" => {
                let spec = params.get("spec").cloned().unwrap_or(Value::Null);
                let parent_id = spec
                    .get("parent")
                    .and_then(|parent| parent.get("id"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        "subagent creation requires the exact live parent agent".to_owned()
                    })?;
                let parent = self.subagents.exact_live_by_id(parent_id)?;
                self.subagents.start_activation(parent, spec).await?
            }
            "sendMessage" | "deliverToMember" => {
                let sender_id = param_str(&params, "senderId")
                    .or_else(|| param_str(&params, "rootId"))
                    .ok_or_else(|| "subagent message requires a live sender".to_owned())?;
                let target_id = param_str(&params, "targetId")
                    .or_else(|| param_str(&params, "childId"))
                    .ok_or_else(|| "subagent message requires a target".to_owned())?;
                let sender = self.subagents.exact_live_by_id(sender_id)?;
                let message_id = self.subagents.send_message(
                    sender,
                    target_id,
                    params.get("content").cloned().unwrap_or(Value::Null),
                )?;
                json!({ "messageId": message_id })
            }
            "interrupt" => {
                let target_id = param_str(&params, "targetId")
                    .ok_or_else(|| "subagent interrupt requires a target".to_owned())?;
                self.subagents.interrupt(target_id)?;
                Value::Null
            }
            "disposeMember" => {
                let child_id = param_str(&params, "childId")
                    .ok_or_else(|| "subagent disposal requires a child id".to_owned())?;
                self.subagents.dispose_member(child_id)?;
                Value::Null
            }
            "drainDescendants" => {
                let parent_ids = params
                    .get("parentIds")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for parent_id in parent_ids.iter().filter_map(Value::as_str) {
                    let parent = self.subagents.exact_live_by_id(parent_id)?;
                    self.subagents.drain_descendants(parent).await?;
                }
                Value::Null
            }
            "drainChildren" => {
                let parent_id = param_str(&params, "parentId")
                    .ok_or_else(|| "subagent drain requires a parent".to_owned())?;
                let ids = params
                    .get("childIds")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                let parent = self.subagents.exact_live_by_id(parent_id)?;
                self.subagents.drain_children(parent, &ids).await?;
                Value::Null
            }
            "waitForTreeWork" => {
                let root_id = param_str(&params, "rootId")
                    .ok_or_else(|| "subagent tree work requires a root".to_owned())?;
                let root = self.subagents.exact_live_by_id(root_id)?;
                let joined = self.subagents.join_tree_work(&root).await?;
                json!(joined)
            }
            "listDescendants" => {
                let root_id = param_str(&params, "rootId")
                    .ok_or_else(|| "subagent listing requires a root session".to_owned())?;
                self.subagents.list_descendants(root_id).await?
            }
            "resolveName" => {
                let caller_id = param_str(&params, "callerId")
                    .ok_or_else(|| "subagent name resolution requires a live caller".to_owned())?;
                let name = param_str(&params, "name")
                    .ok_or_else(|| "subagent name resolution requires a name".to_owned())?;
                let caller = self.subagents.exact_live_by_id(caller_id)?;
                json!(self.subagents.resolve_name(caller, name).await?)
            }
            "activationResult" => {
                let child_id = param_str(&params, "childId")
                    .ok_or_else(|| "subagent result requires a child id".to_owned())?;
                self.subagents.activation_result(child_id).await?
            }
            "prompt" => {
                let request = params.get("request").cloned().unwrap_or(Value::Null);
                let parent_id = request
                    .get("parent")
                    .and_then(|parent| parent.get("id"))
                    .and_then(Value::as_str)
                    .or_else(|| param_str(&request, "parentId"))
                    .ok_or_else(|| {
                        "subagent prompt requires the exact live parent agent".to_owned()
                    })?;
                let target_id = param_str(&request, "childId")
                    .or_else(|| param_str(&request, "targetId"))
                    .ok_or_else(|| "subagent prompt requires a target".to_owned())?;
                let parent = self.subagents.exact_live_by_id(parent_id)?;
                let content = request.get("content").cloned().unwrap_or(Value::Null);
                let message_id = self.subagents.send_message(parent, target_id, content)?;
                json!({ "messageId": message_id })
            }
            _ => return Ok(None),
        };
        Ok(Some(result))
    }
}

impl JsAgentPlaneServiceHandler {
    async fn call_credentials(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        let Some(credentials) = self.credentials.as_ref() else {
            return Ok(None);
        };
        credentials_service_call(credentials, service, params).await
    }

    async fn call_agents(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::Value;
        let Some(method) = service.strip_prefix("agents/") else {
            return Ok(None);
        };
        match method {
            "resolveToolAgent" => {
                let Some(agent_id) = param_str(&params, "agentId") else {
                    return Ok(Some(Value::Null));
                };
                let Some(scope_key) = param_str(&params, "scopeKey") else {
                    return Ok(Some(Value::Null));
                };
                let agent = self
                    .agents
                    .get(&dsh_core::ids::SessionId::from(agent_id.to_owned()))
                    .filter(|agent| {
                        !agent.is_disposed() && agent.scope_key().id().to_string() == scope_key
                    });
                Ok(Some(agent.as_ref().map(agent_facts).unwrap_or(Value::Null)))
            }
            "message" => {
                let agent_id = param_str(&params, "agentId")
                    .ok_or_else(|| "agent message requires a live agent".to_owned())?;
                let agent = self
                    .agents
                    .get(&dsh_core::ids::SessionId::from(agent_id.to_owned()))
                    .ok_or_else(|| "agent message requires the exact live agent".to_owned())?;
                let message_value = params.get("message").cloned().unwrap_or(Value::Null);
                let message = dsh_core_agent::UserMessage::from_value(message_value)
                    .map_err(|error| error.to_string())?;
                match param_str(&params, "kind").unwrap_or("followup") {
                    "steer" => agent.steer(message).map_err(|error| error.to_string())?,
                    "inject" => agent.inject(message).map_err(|error| error.to_string())?,
                    _ => agent.followup(message).map_err(|error| error.to_string())?,
                }
                Ok(Some(Value::Null))
            }
            "appendEvent" => {
                let agent_id = param_str(&params, "agentId")
                    .ok_or_else(|| "session append requires a live agent".to_owned())?;
                let kind = param_str(&params, "kind")
                    .ok_or_else(|| "session append requires an event kind".to_owned())?;
                let agent = self
                    .agents
                    .get(&dsh_core::ids::SessionId::from(agent_id.to_owned()))
                    .ok_or_else(|| "session append requires the exact live agent".to_owned())?;
                agent
                    .append_event(kind, params.get("data").cloned().unwrap_or(Value::Null))
                    .map_err(|error| error.to_string())?;
                Ok(Some(Value::Null))
            }
            "whenIdle" => {
                let agent_id = param_str(&params, "agentId")
                    .ok_or_else(|| "agent idle observation requires a live agent".to_owned())?;
                let agent = self
                    .agents
                    .get(&dsh_core::ids::SessionId::from(agent_id.to_owned()))
                    .ok_or_else(|| {
                        "agent idle observation requires the exact live agent".to_owned()
                    })?;
                agent.when_idle().await;
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }
}

/// Install the agent-plane bridge owner and mirror maintenance: worker
/// projections pull one hydration snapshot per activation scope and receive a
/// full replacement snapshot on every canonical registry mutation.
pub fn install_agent_plane_bridge(
    node_bridge: &Arc<NodeJsBridge>,
    agents: LiveAgentRegistry,
    subagents: Arc<NativeSubagentService>,
    credentials: Option<Arc<HarnessCredentialService>>,
    deepseek_auth: Option<Arc<DeepSeekAuth>>,
    sandbox_policy: Option<Arc<SandboxPolicyService>>,
    approval: Option<Arc<ApprovalService>>,
) {
    node_bridge.set_host_service_handler(Some(Arc::new(JsAgentPlaneServiceHandler {
        agents: agents.clone(),
        subagents: subagents.clone(),
        credentials,
        deepseek_auth,
        sandbox_policy,
        approval,
    })));
    let initial_agents = agent_roster_facts(&agents);
    let initial_subagents = subagents.mirror_snapshot();
    let bridge = node_bridge.clone();
    tokio::spawn(async move {
        bridge
            .push_event(
                "agents/snapshot",
                dsh_prelude::serde_json::json!(initial_agents),
            )
            .await;
        bridge
            .push_event("subagents/snapshot", initial_subagents)
            .await;
    });
    for agent in agents.list() {
        observe_agent_inbox(node_bridge, &agent);
    }
    let bridge = node_bridge.clone();
    let registry = agents.clone();
    agents.observe_lifecycle(move |agent, edge| {
        if edge == dsh_core_agent::AgentLifecycleEdge::Created {
            observe_agent_inbox(&bridge, agent);
        }
        let bridge = bridge.clone();
        let registry = registry.clone();
        tokio::spawn(async move {
            let roster = agent_roster_facts(&registry);
            bridge
                .push_event("agents/snapshot", dsh_prelude::serde_json::json!(roster))
                .await;
        });
    });
    let bridge = node_bridge.clone();
    let service = subagents.clone();
    subagents.observe_mutations(move || {
        let bridge = bridge.clone();
        let service = service.clone();
        tokio::spawn(async move {
            bridge
                .push_event("subagents/snapshot", service.mirror_snapshot())
                .await;
        });
    });
}

/// Forward every settled tool result to the worker as `tools/result`, the
/// event bridged plugins (`present`, structured subagent output) listen on.
struct ToolResultBridge {
    bridge: Arc<NodeJsBridge>,
}

impl dsh_core_tools::units::u022b::ToolResultObserver for ToolResultBridge {
    fn observe(
        &self,
        exec: &dsh_core_tools::units::u022b::ToolRunContext,
        result: &dsh_core_tools::units::u022b::ToolExecutionResult,
    ) -> dsh_core_tools::units::u022b::BoxFuture<'static, Result<(), dsh_core_tools::units::u022b::HarnessError>>
    {
        let args = dsh_prelude::serde_json::json!({
            "callId": exec.call_id.clone(),
            "name": exec.name.clone(),
            "agentId": exec.agent.as_ref().map(|agent| agent.id().to_string()),
            "result": result,
        });
        let bridge = self.bridge.clone();
        Box::pin(async move {
            bridge.push_event("tools/result", args).await;
            Ok(())
        })
    }
}

/// Install the `tools/result` forwarding observer on the composed registry.
pub fn install_tool_result_bridge(
    node_bridge: &Arc<NodeJsBridge>,
    tools: &dsh_core_tools::units::u022a::ToolRegistry,
) {
    tools.add_result_observer(Arc::new(ToolResultBridge {
        bridge: node_bridge.clone(),
    }));
}

pub(super) struct ToolEventLifetime(pub(super) CancelToken);

impl Drop for ToolEventLifetime {
    fn drop(&mut self) {
        self.0.cancel("tool is no longer waiting for the Client");
    }
}

/// Route mirrored tools' question requests through the live Client waterfall.
pub fn install_tool_event_bridge(
    tools: &ToolRegistry,
    agents: LiveAgentRegistry,
    plane: Arc<dsh_cordis::EventPlane>,
) {
    const QUESTION_EVENT: &str = "user-questions/request";
    let waterfall = plane
        .shared_waterfall::<WaterfallCall, Result<Option<Value>, HostWaterfallError>>(
            QUESTION_EVENT,
        );
    tools.install_mirrored_event_handler(Arc::new(move |agent, signal, event, request| {
        let waterfall = waterfall.clone();
        let agents = agents.clone();
        Box::pin(async move {
            if event != QUESTION_EVENT {
                return Ok(Value::Null);
            }
            if agent.is_subagent()
                || agent.is_disposed()
                || !agents
                    .get(&agent.id())
                    .is_some_and(|live| Arc::ptr_eq(&live, &agent))
            {
                return Err("user questions require the exact live root agent".into());
            }
            let Value::Object(fields) = request else {
                return Err("invalid user question request".into());
            };
            let lifetime = ToolEventLifetime(CancelToken::new());
            let subject = AgentHandle::new(agent.id().to_string(), lifetime.0.clone());
            let call = WaterfallCall {
                carrier_agent: Some(subject.clone()),
                request: ForwardedWaterfallRequest {
                    fields,
                    agent: Some(subject),
                    signal: None,
                },
            };
            let dispatch = waterfall.dispatch(call, |_| Box::pin(async { Ok(None) }));
            tokio::select! {
                _ = signal.wait() => Err("question was cancelled".into()),
                result = dispatch => Ok(match result {
                    Ok(Some(value)) => json!({ "value": value }),
                    Ok(None) => Value::Null,
                    Err(error) => json!({ "error": error.to_rejection() }),
                }),
            }
        })
    }));
}

/// Worker `credentials/...` projection operations against the canonical
/// credential service. Shared by the post-boot agent-plane owner and the
/// pre-boot [`CredentialsBridgeHandler`], so rows reading records during
/// their own mount (deepseek-account) are answered.
pub(crate) async fn credentials_service_call(
    credentials: &HarnessCredentialService,
    service: &str,
    params: dsh_prelude::serde_json::Value,
) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::Value;
        let provider: &Arc<dyn CredentialProvider> = &credentials.0;
        let credential_ref = || {
            let raw = param_str(&params, "ref")
                .ok_or_else(|| "credential operation requires a reference".to_owned())?;
            CredentialRef::new(raw).map_err(|error| error.to_string())
        };
        let credential_key = || {
            let raw = param_str(&params, "key")
                .ok_or_else(|| "credential record operation requires a key".to_owned())?;
            CredentialKey::parse(raw).map_err(|error| error.to_string())
        };
        let result: Value = match service.strip_prefix("credentials/").unwrap_or("") {
            "resolve" => {
                let reference = credential_ref()?;
                dsh_prelude::serde_json::to_value(
                    provider
                        .resolve(&reference)
                        .await
                        .map_err(|error| error.message)?,
                )
                .map_err(|error| error.to_string())?
            }
            "describe" => {
                let reference = credential_ref()?;
                dsh_prelude::serde_json::to_value(
                    provider
                        .describe(&reference)
                        .await
                        .map_err(|error| error.message)?,
                )
                .map_err(|error| error.to_string())?
            }
            "set" => {
                let reference = credential_ref()?;
                let value = param_str(&params, "value")
                    .ok_or_else(|| "credential set requires a value".to_owned())?;
                provider
                    .set(&reference, value)
                    .await
                    .map_err(|error| error.message)?;
                Value::Null
            }
            "unset" => {
                let reference = credential_ref()?;
                provider
                    .unset(&reference)
                    .await
                    .map_err(|error| error.message)?;
                Value::Null
            }
            "readRecord" => {
                let key = credential_key()?;
                dsh_prelude::serde_json::to_value(
                    provider
                        .read_record(&key)
                        .await
                        .map_err(|error| error.message)?,
                )
                .map_err(|error| error.to_string())?
            }
            "describeRecord" => {
                let key = credential_key()?;
                dsh_prelude::serde_json::to_value(
                    provider
                        .describe_record(&key)
                        .await
                        .map_err(|error| error.message)?,
                )
                .map_err(|error| error.to_string())?
            }
            "listRecords" => dsh_prelude::serde_json::to_value(
                provider
                    .list_records()
                    .await
                    .map_err(|error| error.message)?,
            )
            .map_err(|error| error.to_string())?,
            "deleteRecord" => {
                let key = credential_key()?;
                provider
                    .delete_record(&key)
                    .await
                    .map_err(|error| error.message)?;
                Value::Null
            }
            _ => return Ok(None),
        };
        Ok(Some(result))
    }

/// Pre-boot owner of worker `credentials/...` operations, resolving the
/// credential service from a weak service view at call time.
pub struct CredentialsBridgeHandler {
    pub services: dsh_cordis::WeakServices,
    pub bridge: std::sync::Weak<NodeJsBridge>,
}

impl CredentialsBridgeHandler {
    /// Oracle `modifyRecord(key, mutate)`: the worker mutator runs under
    /// the native store lock (read-decide-replace). A mutator that throws
    /// leaves the record unchanged and rejects the call.
    async fn modify_record(
        &self,
        credentials: &HarnessCredentialService,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<dsh_prelude::serde_json::Value, String> {
        use dsh_prelude::serde_json::{Value, from_value, to_value};
        let raw = param_str(&params, "key").ok_or("credential record operation requires a key")?;
        let key = CredentialKey::parse(raw).map_err(|error| error.to_string())?;
        let fn_id = param_str(&params, "fnId").ok_or("modifyRecord requires a mutator")?.to_owned();
        let bridge = self.bridge.upgrade().ok_or("the plugin worker has stopped")?;
        let failure: Arc<std::sync::Mutex<Option<String>>> = Arc::default();
        let mut mutate = {
            let failure = failure.clone();
            move |current: Option<CredentialRecord>| -> dsh_prelude::futures::future::BoxFuture<'_, Option<CredentialRecord>> {
                let bridge = bridge.clone();
                let fn_id = fn_id.clone();
                let failure = failure.clone();
                Box::pin(async move {
                    let current = to_value(&current).unwrap_or(Value::Null);
                    match bridge.call_worker_function(&fn_id, vec![current], None).await {
                        Ok(Value::Null) => None,
                        Ok(value) => match from_value::<CredentialRecord>(value) {
                            Ok(record) => Some(record),
                            Err(error) => {
                                *failure.lock().expect("mutation failure poisoned") =
                                    Some(format!("invalid credential record: {error}"));
                                None
                            }
                        },
                        Err((message, _)) => {
                            *failure.lock().expect("mutation failure poisoned") = Some(message);
                            None
                        }
                    }
                })
            }
        };
        let provider: &Arc<dyn CredentialProvider> = &credentials.0;
        let result = provider
            .modify_record(&key, &mut mutate)
            .await
            .map_err(|error| error.message)?;
        if let Some(message) = failure.lock().expect("mutation failure poisoned").take() {
            return Err(message);
        }
        to_value(result).map_err(|error| error.to_string())
    }
}

#[dsh_prelude::async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for CredentialsBridgeHandler {
    async fn call(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        if !service.starts_with("credentials/") {
            return Ok(None);
        }
        let Some(credentials) = self.services.get::<HarnessCredentialService>("credentials") else {
            return Ok(None);
        };
        if service == "credentials/modifyRecord" {
            return self.modify_record(&credentials, params).await.map(Some);
        }
        credentials_service_call(&credentials, service, params).await
    }
}
