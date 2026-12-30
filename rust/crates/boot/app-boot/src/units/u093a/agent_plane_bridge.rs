use super::subagent_service::NativeSubagentService;
use dsh_account_deepseek_auth::units::u004a::DeepSeekAuth;
use dsh_api_gateway::units::u001::types::CancelToken;
use dsh_api_remotes::units::u010b::events::{
    AgentHandle, ForwardedWaterfallRequest, HostWaterfallError, WaterfallCall,
};
use dsh_cordis::js_bridge::{NodeJsBridge, repeat_worker_change};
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
    ComposedSandboxPolicy, SandboxMode, SandboxPolicyService, WritableRootRegistration,
};
use std::sync::{Arc, Mutex};

static AGENT_PRESETS: std::sync::Mutex<
    Option<std::sync::Weak<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
> = std::sync::Mutex::new(None);

/// Register the preset registry whose composed preset ids [`agent_facts`]
/// reports, so worker plugins can answer `agentPresets.composedPreset`.
pub fn set_agent_preset_registry(
    registry: Option<&Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>>,
) {
    *AGENT_PRESETS.lock().expect("agent preset registry slot poisoned") =
        registry.map(Arc::downgrade);
}

fn agent_preset_registry()
-> Option<Arc<dsh_preset_agent_preset_registry::units::u103b::Registry>> {
    AGENT_PRESETS
        .lock()
        .expect("agent preset registry slot poisoned")
        .as_ref()
        .and_then(std::sync::Weak::upgrade)
}

static TOOL_REGISTRY: std::sync::Mutex<Option<ToolRegistry>> = std::sync::Mutex::new(None);

/// Host tool schemas an agent's scope offers beneath any root registry, for
/// rc.3 `agent.ctx.tools` reads before the agent's first step (each step
/// refreshes them).
fn native_tool_facts(agent: &dsh_core_agent::Agent) -> Value {
    let Some(registry) = TOOL_REGISTRY
        .lock()
        .expect("tool registry slot poisoned")
        .clone()
    else {
        return Value::Null;
    };
    offered_tools(&registry, agent)
}

fn offered_tools(registry: &ToolRegistry, agent: &dsh_core_agent::Agent) -> Value {
    let schemas: Vec<_> = registry
        .definitions_beneath_roots(Some(agent.scope_key()))
        .iter()
        .filter(|tool| registry.available(&tool.name, agent))
        .map(|tool| tool.schema())
        .collect();
    dsh_prelude::serde_json::to_value(schemas).unwrap_or(Value::Null)
}

/// How many events of each live Session its plugins knew of when their worker
/// ended, by Session token. The next worker reads the whole log again, but
/// does not announce these.
static HEARD: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<u64, usize>>> =
    std::sync::LazyLock::new(Default::default);

fn remember_heard(agents: &LiveAgentRegistry) {
    let heard = agents.list().iter().map(|agent| (agent.session().token(), agent.event_count())).collect();
    *HEARD.lock().expect("heard events poisoned") = heard;
}

fn heard(agent: &dsh_core_agent::Agent) -> usize {
    HEARD.lock().expect("heard events poisoned").get(&agent.session().token()).copied().unwrap_or(0)
}

/// Whether the agent has worked, beyond what a copied Session brought along. A
/// plugin process that starts again hears of such an agent as resumed.
fn has_own_turn(agent: &dsh_core_agent::Agent) -> bool {
    let own = agent.inherited_event_count().get() as usize;
    agent.session().read_events(|events| events.iter().skip(own).any(|event| event.kind == "turn/start"))
}

/// Mirrorable facts for one live agent. `parentSessionId`/`cwd` are the
/// session-header facts plugin code reads synchronously in the oracle.
pub fn agent_facts(agent: &Arc<dsh_core_agent::Agent>) -> dsh_prelude::serde_json::Value {
    let header = agent.header();
    let parent = header.parent_session.as_ref().map(|id| id.to_string());
    let scope = agent.scope_key().id();
    let presets = agent_preset_registry();
    let mut options = dsh_prelude::serde_json::json!(agent.options());
    if let Some(depth) = agent.runtime_depth() {
        options["subagentDepth"] = depth.into();
    }
    dsh_prelude::serde_json::json!({
        "id": agent.id().to_string(),
        "scopeKey": scope.to_string(),
        // The preset layer the worker resolves this agent's services in. The
        // desktop Host sends no pre-step, so agent facts are its only source.
        "routingKey": presets.as_ref().and_then(|presets| presets.generation_key_for_scope(scope)),
        "parentSessionId": parent,
        "delegationDepth": header.delegation_depth,
        "cwd": header.cwd,
        "header": header,
        "options": options,
        // `agent.model.current()` as of `modelCurrentAt` events; the worker
        // folds its own mirror instead once that mirror reaches the count.
        "modelCurrentAt": agent.event_count(),
        "modelCurrent": agent.model_current(),
        "isSubagent": agent.is_subagent(),
        "firstLiveSeq": agent.session().first_live_seq(),
        "firstLifecycleSeq": agent.session().first_lifecycle_seq(),
        "heardSeq": heard(agent),
        "inheritedEventCount": agent.session().inherited_event_count(),
        "source": if agent.is_new() && !has_own_turn(agent) { "startup" } else { "resume" },
        "presetId": presets.and_then(|presets| presets.composed_preset_for_scope(scope)),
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

/// `agents/inbox` for one change. A message at the end of its queue goes alone,
/// with its place: a chat whose subagents all report during one turn would
/// otherwise send every report as often as others follow it.
fn inbox_change(agent: &dsh_core_agent::Agent, inserted: Option<&dsh_core_agent::UserMessage>) -> Value {
    let state = agent.inbox_state();
    let place = inserted.and_then(|message| {
        [("nextStep", &state.next_step), ("nextTurn", &state.next_turn)]
            .into_iter()
            .find(|(_, queue)| queue.last().is_some_and(|last| last.id() == message.id()))
    });
    let (Some(message), Some((queue, messages))) = (inserted, place) else {
        return inbox_facts(agent, inserted);
    };
    dsh_prelude::serde_json::json!({
        "agentId": agent.id().to_string(),
        "inserted": message.as_value(),
        "appended": { "queue": queue, "at": messages.len() - 1 },
    })
}

/// Mirror one live agent's inbox changes into the worker so bridged plugins
/// read `agent.inbox` and receive `agent/inbox/inserted` outside pre-steps.
/// They share the queue of the agents, so that the worker knows the agent
/// first and the last change it receives is the inbox as it is.
fn observe_agent_inbox(
    node_bridge: &Arc<NodeJsBridge>,
    agent: &Arc<dsh_core_agent::Agent>,
    changes: MirrorChanges,
) {
    let bridge = node_bridge.clone();
    let weak = Arc::downgrade(agent);
    let queue = std::sync::Mutex::new(changes);
    agent.observe_inbox(move |notification| {
        let Some(agent) = weak.upgrade() else {
            return;
        };
        let inserted = match &notification {
            dsh_core_agent::InboxNotification::Inserted(message) => Some(message.clone()),
            _ => None,
        };
        if let Some(message) = &inserted
            && super::plugin_maintenance::offer(&bridge, &agent, message, || inbox_facts(&agent, Some(message)))
        {
            return;
        }
        // Held from reading the inbox to queueing it, so that of two changes at
        // once the later reading is sent last.
        let queue = queue.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        queue.send(MirrorChange::Inbox(inbox_change(&agent, inserted.as_ref())));
    });
}

fn agent_roster_facts(registry: &LiveAgentRegistry) -> Vec<dsh_prelude::serde_json::Value> {
    registry.list().iter().map(agent_facts).collect()
}

/// Facts plus the agent's host tool schemas. Rosters carry them only for a
/// newly created agent (or every agent after a worker restart); the worker
/// keeps an agent's last catalog when its facts omit `nativeTools`, and every
/// model step refreshes it.
fn agent_facts_with_tools(agent: &Arc<dsh_core_agent::Agent>) -> Value {
    let mut facts = agent_facts(agent);
    if let Value::Object(map) = &mut facts {
        map.insert("nativeTools".into(), native_tool_facts(agent));
    }
    facts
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
    /// Writable-root grants plugins hold, by the id their disposer releases.
    writable_roots: std::sync::Mutex<std::collections::HashMap<u64, WritableRootRegistration>>,
    next_writable_root: std::sync::atomic::AtomicU64,
    /// Host-tool runs a plugin started through `tools/executeHost`, by the
    /// worker's request id, so its AbortSignal can stop them.
    host_tool_runs: std::sync::Mutex<
        std::collections::HashMap<String, dsh_core_tools::units::u022b::ToolSignal>,
    >,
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

/// The policy one JS tool call carries. The file tools of the shipped package
/// don't say which call made them, so what their program lends is their mode.
/// Every other tool gets it only when it names that call: a workflow, terminal
/// or subagent it starts would keep it after the program.
fn tool_policy_facts(
    mut policy: ComposedSandboxPolicy,
    inherited: Option<SandboxMode>,
    tool: Option<&str>,
) -> Value {
    let writes_files = matches!(tool, Some("write" | "edit" | "apply_patch" | "str_replace_editor"));
    match inherited {
        Some(mode) if writes_files => {
            policy.mode = mode;
            sandbox_policy_facts(policy)
        }
        Some(mode) => {
            let mut facts = sandbox_policy_facts(policy);
            facts["parentMode"] = mode.as_str().into();
            facts
        }
        None => sandbox_policy_facts(policy),
    }
}

/// The policy a live Session has right now, outside any tool call.
fn standing_policy(agents: &LiveAgentRegistry, policy: &SandboxPolicyService, params: &Value) -> Result<Value, String> {
    let agent = param_str(params, "sessionId")
        .and_then(|id| agents.get(&dsh_core::ids::SessionId::from(id.to_owned())))
        .filter(|agent| !agent.is_disposed())
        .ok_or("sandbox policy resolution requires a live session")?;
    policy.resolve(Some(&agent), None).map(sandbox_policy_facts)
}

fn param_str<'a>(params: &'a dsh_prelude::serde_json::Value, key: &str) -> Option<&'a str> {
    params
        .get(key)
        .and_then(dsh_prelude::serde_json::Value::as_str)
}

impl JsAgentPlaneServiceHandler {
    /// rc.3 lets a root registry's own tool call a host tool it got from its
    /// view. The call runs through the registry's pipeline, so approvals,
    /// permission presets and tool hooks apply exactly as on a model step.
    async fn execute_host_tool(&self, params: Value) -> Result<Value, String> {
        use dsh_core_tools::units::u022b::{ToolExecutionInput, ToolSignal};
        let request = param_str(&params, "request")
            .ok_or("tools/executeHost needs a request id")?
            .to_owned();
        let name = param_str(&params, "name").ok_or("tools/executeHost needs a tool name")?;
        let agent_id = param_str(&params, "agentId").ok_or("tools/executeHost needs an agent")?;
        let agent = self.exact_live_agent(agent_id, param_str(&params, "scopeKey"))?;
        let registry = TOOL_REGISTRY
            .lock()
            .expect("tool registry slot poisoned")
            .clone()
            .ok_or("the host tool registry is unavailable")?;
        if !registry.available(name, &agent) {
            return Err(format!("tool \"{name}\" is not available to this agent"));
        }
        let signal = ToolSignal::new();
        self.host_tool_runs
            .lock()
            .expect("host tool runs poisoned")
            .insert(request.clone(), signal.clone());
        let call_id = param_str(&params, "callId")
            .map(str::to_owned)
            .unwrap_or_else(|| format!("plugin-{request}"));
        let mut input = ToolExecutionInput::root(
            call_id,
            name,
            params.get("args").cloned().unwrap_or_else(|| json!({})),
            signal,
        );
        input.agent = Some(agent);
        // A program's nested call keeps its place under the program's own call.
        input.root_call_id = param_str(&params, "rootCallId").map(str::to_owned);
        input.parent = params["parent"].as_u64();
        let result = registry.execute_beneath_roots(input).await;
        self.host_tool_runs
            .lock()
            .expect("host tool runs poisoned")
            .remove(&request);
        dsh_prelude::serde_json::to_value(result).map_err(|error| error.to_string())
    }

    /// Oracle `tools.execute(batch)` for a worker plugin: the Host runs the
    /// calls with the scheduling, policy and hooks of a model step.
    async fn execute_batch(&self, params: Value) -> Result<Value, String> {
        use dsh_core_tools::units::u022b::{
            HarnessError, ToolBatchInput, ToolBatchLog, ToolCallBlock, ToolSignal,
        };
        let request = param_str(&params, "request").ok_or("tools/executeBatch needs a request id")?.to_owned();
        let registry = TOOL_REGISTRY
            .lock()
            .expect("tool registry slot poisoned")
            .clone()
            .ok_or("the host tool registry is unavailable")?;
        let calls = params["calls"]
            .as_array()
            .ok_or("tools.execute expects a batch of calls")?
            .iter()
            .map(|call| {
                let field = |name: &str| param_str(call, name).unwrap_or_default().to_owned();
                ToolCallBlock::new(field("id"), field("name"), field("arguments"))
            })
            .collect();
        let signal = ToolSignal::new();
        if params["aborted"] == true {
            signal.abort(HarnessError::abort("tool call aborted", "ABORTED"));
        }
        let mut input = ToolBatchInput::new(calls, signal.clone());
        input.max_parallel_tool_calls = params["maxParallelToolCalls"].as_u64().map(|limit| limit as usize);
        input.agent = match param_str(&params, "agentId") {
            Some(_) => Some(live_agent(&self.agents, &params)?),
            None => None,
        };
        input.log = params["log"]["turn"].as_u64().zip(params["log"]["step"].as_u64())
            .map(|(turn, step)| ToolBatchLog { turn, step });
        let runs = || self.host_tool_runs.lock().expect("host tool runs poisoned");
        runs().insert(request.clone(), signal);
        let outcome = registry.execute_batch(input).await;
        runs().remove(&request);
        let batch = outcome.map_err(|error| error.to_string())?;
        Ok(json!({
            "results": batch.results.iter()
                .map(|row| json!({ "callId": row.call_id, "result": row.result }))
                .collect::<Vec<_>>(),
            "additionalContexts": batch.additional_contexts,
            "concluded": batch.concluded,
        }))
    }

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

fn live_agent(
    agents: &dsh_core_agent::LiveAgentRegistry,
    params: &Value,
) -> Result<Arc<dsh_core_agent::Agent>, String> {
    agents
        .get(&dsh_core::ids::SessionId::from(param_str(params, "agentId").unwrap_or_default().to_owned()))
        .ok_or_else(|| "the agent is no longer live".to_owned())
}

/// Oracle `Agent.cancel(cause, {keepInbox})`, answered with the queues left.
fn cancel_agent(agents: &dsh_core_agent::LiveAgentRegistry, params: &Value) -> Result<Value, String> {
    let cause = dsh_prelude::serde_json::from_value(params["cause"].clone())
        .map_err(|error| format!("agent.cancel cause: {error}"))?;
    let agent = live_agent(agents, params)?;
    agent.cancel(cause, params["keepInbox"] == true).map_err(|error| error.to_string())?;
    Ok(inbox_facts(&agent, None))
}

/// How long a plugin's message waits for the turn it opens. The turn opens
/// without the worker, which stands still meanwhile.
const TURN_OPENS_WITHIN: std::time::Duration = std::time::Duration::from_millis(250);

/// Oracle `Agent.send`: a message that wakes an idle agent returns with its
/// turn open and the message claimed. With `offered`, the worker first tells its
/// listeners of the message and then asks for `agents/settleOffer`.
fn deliver_message(agents: &dsh_core_agent::LiveAgentRegistry, params: &Value) -> Result<Value, String> {
    use dsh_core_agent::{InboxTarget, UserMessage};
    let agent = live_agent(agents, params)?;
    let message = UserMessage::from_value(params["message"].clone()).map_err(|error| error.to_string())?;
    let target = param_str(params, "target").and_then(InboxTarget::parse);
    let (logged, claims) = (agent.event_count(), agent.claims());
    let opens = !agent.is_driven();
    let offered = super::plugin_maintenance::deliver_own(|| {
        match param_str(params, "kind").unwrap_or("followup") {
            "steer" => agent.steer(message),
            "inject" => agent.inject(message),
            "send" => {
                let target = target.ok_or("an inbox target is next-turn or next-step")?;
                agent.send(message, target, params["wakeup"] == true)
            }
            _ => agent.followup(message),
        }
        .map_err(|error| error.to_string())
    })?;
    let mut answer = after_message(&agent, logged, opens.then_some(claims))?;
    answer["offered"] = offered;
    Ok(answer)
}

/// The worker's listeners have heard of its message: the turn starts, unless
/// one of them holds it.
fn settle_offer(agents: &dsh_core_agent::LiveAgentRegistry, params: &Value) -> Result<Value, String> {
    let agent = live_agent(agents, params)?;
    let (logged, claims) = (agent.event_count(), agent.claims());
    super::plugin_maintenance::settle_offer(&agent.id().to_string());
    after_message(&agent, logged, Some(claims))
}

/// The queues and the events from `logged` on. A message that opens a turn is
/// waited for until the turn has claimed it, which raises `claims`.
fn after_message(agent: &dsh_core_agent::Agent, logged: usize, claims: Option<u64>) -> Result<Value, String> {
    let asked = std::time::Instant::now();
    while claims == Some(agent.claims()) && agent.is_driven() && asked.elapsed() < TURN_OPENS_WITHIN {
        std::thread::sleep(std::time::Duration::from_micros(200));
    }
    let mut answer = inbox_facts(agent, None);
    answer["turn"] = agent.active_turn().into();
    answer["events"] = dsh_prelude::serde_json::to_value(agent.events_from(logged)).map_err(|error| error.to_string())?;
    Ok(answer)
}

/// Oracle `Agent.status`, which is `running` from the wake on.
fn plugin_status(agent: &dsh_core_agent::Agent) -> Value {
    if agent.is_driven() { "running".into() } else { dsh_prelude::serde_json::json!(agent.status()) }
}

/// Oracle `Inbox` changes, answered with the queues after them.
fn change_inbox(agents: &dsh_core_agent::LiveAgentRegistry, params: &Value) -> Result<Value, String> {
    use dsh_core_agent::{InboxTarget, UserMessage};
    let agent = live_agent(agents, params)?;
    let target = || {
        param_str(params, "target")
            .and_then(InboxTarget::parse)
            .ok_or_else(|| "an inbox target is next-turn or next-step".to_owned())
    };
    let message = || UserMessage::from_value(params["message"].clone()).map_err(|error| error.to_string());
    let message_id = param_str(params, "messageId").unwrap_or_default();
    let text = |error: dsh_core_agent::AgentError| error.to_string();
    let result = match param_str(params, "operation").unwrap_or_default() {
        "clear" => agent.clear_inbox().map(|()| Value::Null).map_err(text)?,
        "append" => agent.inbox_append(target()?, message()?).map(|()| Value::Null).map_err(text)?,
        "prepend" => agent.inbox_prepend(target()?, message()?).map(|()| Value::Null).map_err(text)?,
        "replace" => agent.replace_inbox_message(message_id, message()?).map_err(text)?.into(),
        "remove" => agent.remove_inbox_message(message_id).map_err(text)?.into(),
        "splice" => {
            let inserted = params["inserted"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|message| UserMessage::from_value(message.clone()).map_err(|error| error.to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            let coordinate = |name: &str| params[name].as_f64().unwrap_or(f64::INFINITY);
            agent
                .splice_inbox_numeric(target()?, coordinate("start"), coordinate("deleteCount"), inserted)
                .map_err(text)?
                .iter()
                .map(|message| message.as_value().clone())
                .collect::<Vec<_>>()
                .into()
        }
        other => return Err(format!("unknown inbox operation {other:?}")),
    };
    let mut answer = inbox_facts(&agent, None);
    answer["result"] = result;
    Ok(answer)
}

/// `exec.deferContext` and `exec.concludeTurn` outside the tool's own body. As
/// in the oracle, a call made after the tool's result has no effect.
fn shared_tool_context(service: &str, params: &Value) -> Result<Value, String> {
    use dsh_core_tools::units::u022b::ToolRunContext;
    let token = params["token"].as_u64().unwrap_or_default();
    if service == "tools/concludeTurn" {
        ToolRunContext::conclude_shared(token);
    } else {
        let context = dsh_prelude::serde_json::from_value(params["context"].clone())
            .map_err(|error| format!("exec.deferContext expects a user message: {error}"))?;
        ToolRunContext::defer_shared(token, context);
    }
    Ok(Value::Null)
}

/// Oracle `Session.append` for a worker plugin: one event, or a batch of which
/// all or none are committed. Answers every committed event from `from`, the
/// first index the worker has not confirmed, through the new ones.
fn commit_event(
    agents: &dsh_core_agent::LiveAgentRegistry,
    params: &dsh_prelude::serde_json::Value,
) -> Result<dsh_prelude::serde_json::Value, String> {
    use dsh_prelude::serde_json::{Value, json, to_value};
    let id = param_str(params, "agentId").unwrap_or_default();
    let agent = agents
        .get(&dsh_core::ids::SessionId::from(id.to_owned()))
        .ok_or_else(|| "session append requires the exact live agent".to_owned())?;
    let input = |params: &Value| {
        let set = |name: &str| params.get(name).filter(|value| !value.is_null()).cloned();
        Ok::<_, String>(dsh_core_session::units::u023a::SessionEventInput {
            kind: param_str(params, "kind").ok_or("session append requires an event kind")?.to_owned(),
            data: params.get("data").cloned().unwrap_or(Value::Null),
            surface_op: set("surfaceOp"),
            source_event_seqs: set("sourceEventSeqs"),
            ignorable: None,
            time: None,
        })
    };
    let inputs = match params["batch"].as_array() {
        Some(batch) => batch.iter().map(input).collect::<Result<Vec<_>, _>>()?,
        None => vec![input(params)?],
    };
    let committed = agent.session().append_many(&inputs).map_err(|error| error.to_string())?;
    let Some(last) = committed.last() else { return Ok(json!({ "events": [] })) };
    let through = last.seq.get() as usize;
    let from = params.get("from").and_then(Value::as_u64).unwrap_or(0) as usize;
    let events = (from.min(through)..=through)
        .filter_map(|index| agent.event_at(index))
        .map(to_value)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(json!({ "events": events }))
}

#[dsh_prelude::async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for JsAgentPlaneServiceHandler {
    fn call_sync(
        &self,
        service: &str,
        params: &dsh_prelude::serde_json::Value,
    ) -> Option<Result<dsh_prelude::serde_json::Value, String>> {
        if service == "agents/beginMaintenance" {
            let id = param_str(params, "agentId").unwrap_or_default();
            return Some(super::plugin_maintenance::begin(&self.agents, id));
        }
        if service == "agents/commitEvent" {
            return Some(commit_event(&self.agents, params));
        }
        if service == "tools/deferContext" || service == "tools/concludeTurn" {
            return Some(shared_tool_context(service, params));
        }
        // The plain facts, without tools: the worker stands still until it has them.
        if service == "agents/facts" {
            return Some(live_agent(&self.agents, params).map(|agent| agent_facts(&agent)));
        }
        if service == "agents/status" {
            return Some(live_agent(&self.agents, params).map(|agent| plugin_status(&agent)));
        }
        if service == "agents/message" {
            return Some(deliver_message(&self.agents, params));
        }
        if service == "agents/settleOffer" {
            return Some(settle_offer(&self.agents, params));
        }
        if service == "agents/wake" {
            return Some(live_agent(&self.agents, params).map(|agent| {
                agent.wake();
                Value::Null
            }));
        }
        if service == "agents/cancel" {
            return Some(cancel_agent(&self.agents, params));
        }
        if service == "agents/inboxNow" {
            return Some(Ok(live_agent(&self.agents, params).map_or(Value::Null, |agent| inbox_facts(&agent, None))));
        }
        if service == "agents/inboxChange" {
            return Some(change_inbox(&self.agents, params));
        }
        if service == "subagents/capacity" {
            let root = param_str(params, "rootId").ok_or_else(|| "missing root id".to_owned());
            return Some(root.map(|root| self.subagents.capacity(&root.to_owned().into())));
        }
        if service == "deepseekAuth/snapshot" {
            let auth = self.deepseek_auth.as_ref()?;
            return Some(Ok(super::deepseek_auth_bridge::snapshot(auth, params["route"].as_str())));
        }
        if service != "sandboxPolicy/sessionSnapshot" {
            return None;
        }
        let policy = self.sandbox_policy.as_ref()?;
        Some(standing_policy(&self.agents, policy, params))
    }

    /// An agent turn may call into the worker at any step; keep it resident.
    fn idle_pin(&self) -> Option<String> {
        self.agents
            .list()
            .iter()
            .find(|agent| agent.active_turn().is_some())
            .map(|agent| format!("agent {} is in a turn", agent.id().as_str()))
    }

    fn worker_exited(&self) {
        remember_heard(&self.agents);
        super::plugin_maintenance::release_all();
    }

    async fn call(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::{Value, json};
        if service == "mirror/snapshot" {
            return Ok(Some(json!({
                "agents": self.agents.list().iter().map(agent_facts_with_tools).collect::<Vec<_>>(),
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
        // rc.3 rebinds an Agent's preset layer synchronously inside mount and
        // recompose; the worker re-reads the Agent's facts once they settle.
        if service == "agents/facts" {
            let agent_id = param_str(&params, "agentId").ok_or("agents/facts needs an agent")?;
            let agent = self.exact_live_agent(agent_id, param_str(&params, "scopeKey"))?;
            return Ok(Some(agent_facts_with_tools(&agent)));
        }
        if service == "tools/executeHost" {
            return self.execute_host_tool(params).await.map(Some);
        }
        if service == "tools/executeBatch" {
            return self.execute_batch(params).await.map(Some);
        }
        if service == "tools/abortHost" {
            let signal = param_str(&params, "request").and_then(|request| {
                self.host_tool_runs
                    .lock()
                    .expect("host tool runs poisoned")
                    .remove(request)
            });
            if let Some(signal) = signal {
                signal.abort(dsh_core_tools::units::u022b::HarnessError::abort(
                    "tool call aborted",
                    "ABORTED",
                ));
            }
            return Ok(Some(Value::Null));
        }
        if service == "sandboxPolicy/toolSnapshot" {
            let Some(policy) = &self.sandbox_policy else {
                return Ok(None);
            };
            let agent = match param_str(&params, "agentId") {
                Some(id) => Some(self.exact_live_agent(id, param_str(&params, "scopeKey"))?),
                None => None,
            };
            let inherited = policy.inherited_mode(agent.as_ref(), params["parent"].as_u64());
            return Ok(Some(tool_policy_facts(
                policy.resolve(agent.as_ref(), None)?,
                inherited,
                param_str(&params, "name"),
            )));
        }
        if service == "approval/setPolicy" {
            let Some(approval) = &self.approval else {
                return Ok(None);
            };
            let id = param_str(&params, "agentId")
                .ok_or_else(|| "approval policy requires a live agent".to_owned())?;
            let agent = self
                .agents
                .get(&dsh_core::ids::SessionId::from(id.to_owned()))
                .filter(|agent| !agent.is_disposed())
                .ok_or_else(|| "approval policy requires the exact live agent".to_owned())?;
            let policy = param_str(&params, "policy")
                .ok_or_else(|| "approval policy requires a policy".to_owned())?;
            let policy = dsh_interaction_user_approval::units::u009c::parse_approval_policy(policy)
                .map_err(|error| error.to_string())?;
            let agent: Arc<dyn ApprovalAgent> = agent;
            approval
                .set_policy(&agent, policy)
                .map_err(|error| error.to_string())?;
            return Ok(Some(Value::Null));
        }
        if service == "sandboxPolicy/registerWritableRoot" {
            let Some(policy) = &self.sandbox_policy else {
                return Ok(None);
            };
            let id = param_str(&params, "sessionId")
                .ok_or_else(|| "writable root registration requires a live session".to_owned())?;
            let agent = self
                .agents
                .get(&dsh_core::ids::SessionId::from(id.to_owned()))
                .filter(|agent| !agent.is_disposed())
                .ok_or_else(|| "writable root registration requires a live session".to_owned())?;
            let directory = param_str(&params, "directory")
                .ok_or_else(|| "writable root registration requires a directory".to_owned())?;
            let registration =
                policy.register_writable_root(&agent.session(), directory.into())?;
            let registration_id = self
                .next_writable_root
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                + 1;
            self.writable_roots
                .lock()
                .expect("writable root registrations poisoned")
                .insert(registration_id, registration);
            return Ok(Some(json!({ "registrationId": registration_id })));
        }
        if service == "sandboxPolicy/unregisterWritableRoot" {
            if let Some(id) = params.get("registrationId").and_then(Value::as_u64) {
                // Dropping the registration removes the grant.
                self.writable_roots
                    .lock()
                    .expect("writable root registrations poisoned")
                    .remove(&id);
            }
            return Ok(Some(Value::Null));
        }
        if service == "permissions/runtimeContexts" {
            let id = param_str(&params, "agentId").ok_or("missing live agent id")?;
            let agent = self.exact_live_agent(id, param_str(&params, "scopeKey"))?;
            let mut entries = Vec::new();
            if let Some(policy) = &self.sandbox_policy {
                entries.push(json!({
                    "name": "sandbox:policy",
                    "order": SANDBOX_POLICY_CONTEXT_ORDER,
                    "text": policy.resolve(Some(&agent), None)?.render_context(),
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
                self.subagents.start_when_free(parent, spec).await?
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
                ).await?;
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
                    if let Ok(parent) = self.subagents.exact_live_by_id(parent_id) {
                        self.subagents.drain_descendants(parent).await?;
                    }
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
                let message_id = self.subagents.send_message(parent, target_id, content).await?;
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
            "dispose" => {
                let agent_id = param_str(&params, "agentId")
                    .ok_or_else(|| "agent disposal requires an agent id".to_owned())?;
                self.agents
                    .dispose(&dsh_core::ids::SessionId::from(agent_id.to_owned()));
                Ok(Some(Value::Null))
            }
            "maintenanceCancelled" => {
                let id = param_str(&params, "agentId").unwrap_or_default();
                Ok(Some(super::plugin_maintenance::cancelled(id).await))
            }
            "endMaintenance" => {
                super::plugin_maintenance::end(param_str(&params, "agentId").unwrap_or_default());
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
                // A turn another message opened meanwhile is not over.
                Ok(Some((!agent.is_driven()).then(|| agent.turn_boundary().last_turn).into()))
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
    subagents.bind_provider_callbacks(node_bridge);
    if let Some(approval) = &approval {
        super::agent_waits::tell_plugins(node_bridge, approval);
    }
    node_bridge.set_host_service_handler(Some(Arc::new(JsAgentPlaneServiceHandler {
        agents: agents.clone(),
        subagents: subagents.clone(),
        credentials,
        deepseek_auth,
        sandbox_policy,
        approval,
        writable_roots: Default::default(),
        next_writable_root: Default::default(),
        host_tool_runs: Default::default(),
    })));
    super::plugin_default_model::mirror(node_bridge);
    let changes = follow_mirrors(node_bridge.clone(), agents.clone(), subagents.clone());
    for agent in agents.list() {
        observe_agent_inbox(node_bridge, &agent, changes.clone());
    }
    let bridge = node_bridge.clone();
    let agent_changes = changes.clone();
    agents.observe_lifecycle(move |agent, edge| {
        let created = edge == dsh_core_agent::AgentLifecycleEdge::Created;
        if created {
            observe_agent_inbox(&bridge, agent, agent_changes.clone());
        }
        agent_changes.send(MirrorChange::Agents(created.then(|| agent.id())));
    });
    subagents.observe_mutations(move || {
        changes.send(MirrorChange::Subagents);
    });
}

enum MirrorChange {
    /// The live agents changed; the one named has just been created.
    Agents(Option<dsh_core::ids::SessionId>),
    Subagents,
    /// An agent's inbox after a change.
    Inbox(dsh_prelude::serde_json::Value),
}

/// The changes heard since the last send. Each list holds every live agent or
/// subagent, so one list stands for all of them.
#[derive(Default)]
struct PendingMirrors {
    agents: bool,
    subagents: bool,
    created: std::collections::HashSet<String>,
    inbox: Vec<Value>,
    /// The worker has to know an agent before it hears of its messages.
    inbox_of_created: Vec<Value>,
}

impl PendingMirrors {
    fn is_empty(&self) -> bool {
        !self.agents && !self.subagents && self.inbox.is_empty() && self.inbox_of_created.is_empty()
    }

    fn add(&mut self, change: MirrorChange) {
        match change {
            MirrorChange::Agents(created) => {
                self.agents = true;
                self.created.extend(created.map(|id| id.to_string()));
            }
            MirrorChange::Subagents => self.subagents = true,
            MirrorChange::Inbox(facts) => {
                let of_created = facts["agentId"].as_str().is_some_and(|id| self.created.contains(id));
                if of_created {
                    self.inbox_of_created.push(facts);
                } else {
                    self.inbox.push(facts);
                }
            }
        }
    }
}

#[derive(Clone)]
struct MirrorChanges {
    pending: Arc<Mutex<PendingMirrors>>,
    wake: tokio::sync::mpsc::Sender<()>,
}

struct MirrorBatches {
    pending: Arc<Mutex<PendingMirrors>>,
    wake: tokio::sync::mpsc::Receiver<()>,
}

impl MirrorChanges {
    fn channel() -> (Self, MirrorBatches) {
        let pending = Arc::default();
        let (wake, receiver) = tokio::sync::mpsc::channel(1);
        (Self { pending: Arc::clone(&pending), wake }, MirrorBatches { pending, wake: receiver })
    }

    fn send(&self, change: MirrorChange) {
        let mut pending = self.pending.lock().expect("pending mirrors poisoned");
        if self.wake.is_closed() {
            return;
        }
        let was_empty = pending.is_empty();
        pending.add(change);
        // Mutations share the next roster reads; inbox events still keep their order.
        if was_empty {
            let _ = self.wake.try_send(());
        }
    }
}

impl MirrorBatches {
    async fn recv(&mut self) -> Option<PendingMirrors> {
        self.wake.recv().await?;
        Some(std::mem::take(&mut *self.pending.lock().expect("pending mirrors poisoned")))
    }
}

impl Drop for MirrorBatches {
    fn drop(&mut self) {
        self.wake.close();
        let pending = std::mem::take(
            &mut *self.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        drop(pending);
    }
}

/// Send the worker the live agents and subagents now, and again after
/// changes. One task reads and sends them, so an older list never arrives
/// after a newer one. Changes that arrive while it sends share the next lists.
fn follow_mirrors(
    bridge: Arc<NodeJsBridge>,
    agents: LiveAgentRegistry,
    subagents: Arc<NativeSubagentService>,
) -> MirrorChanges {
    let (sender, mut changes) = MirrorChanges::channel();
    // The registries hold senders, so this task must not keep them alive.
    let subagents = Arc::downgrade(&subagents);
    let initial = (
        dsh_prelude::serde_json::json!(agent_roster_facts(&agents)),
        subagents.upgrade().map(|subagents| subagents.mirror_snapshot()),
    );
    tokio::spawn(async move {
        // `agent/created` listeners look up the tree of the agent they hear of.
        if let Some(snapshot) = initial.1.clone() {
            bridge.push_event("subagents/snapshot", snapshot).await;
        }
        bridge.push_event("agents/snapshot", initial.0).await;
        // A resident's root is an agent, so the links go again after those.
        if let Some(snapshot) = initial.1 {
            bridge.push_event("subagents/snapshot", snapshot).await;
        }
        while let Some(pending) = changes.recv().await {
            for facts in pending.inbox {
                bridge.push_event("agents/inbox", facts).await;
            }
            if let Some(subagents) = subagents.upgrade().filter(|_| !pending.created.is_empty()) {
                bridge.push_event("subagents/snapshot", subagents.mirror_snapshot()).await;
            }
            if pending.agents {
                let roster: Vec<_> = agents
                    .list()
                    .iter()
                    .map(|live| {
                        if pending.created.contains(live.id().as_str()) {
                            agent_facts_with_tools(live)
                        } else {
                            agent_facts(live)
                        }
                    })
                    .collect();
                bridge.push_event("agents/snapshot", dsh_prelude::serde_json::json!(roster)).await;
            }
            if let Some(subagents) = subagents.upgrade().filter(|_| pending.subagents) {
                bridge.push_event("subagents/snapshot", subagents.mirror_snapshot()).await;
            }
            for facts in pending.inbox_of_created {
                bridge.push_event("agents/inbox", facts).await;
            }
        }
    });
    sender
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
        let mut args = dsh_core_tools::units::u022a::js_mirror::call_facts(exec);
        args["agentId"] = exec.agent.as_ref().map(|agent| agent.id().to_string()).into();
        args["result"] = dsh_prelude::serde_json::json!(result);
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
    *TOOL_REGISTRY.lock().expect("tool registry slot poisoned") = Some(tools.clone());
    // The worker leaves `dsh-tool-call-timeout-policy` to the Host. Only plugin
    // tools have a limit. It spans what other plugins do around the call.
    tools.prepend_execute_listener(Arc::new(
        dsh_guard_timeout_policy::units::u042a::TimeoutExecuteListener::new(Arc::new(tools.clone())),
    ));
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

/// Pre-boot owner of the default approval policy. A plugin may read it while
/// it is activated, which is before the agent plane is installed.
pub struct ApprovalPolicyBridgeHandler(pub dsh_cordis::WeakServices);

#[dsh_prelude::async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for ApprovalPolicyBridgeHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        self.call_sync(service, &params).transpose()
    }

    fn call_sync(&self, service: &str, _params: &Value) -> Option<Result<Value, String>> {
        if service != "approval/defaultPolicy" {
            return None;
        }
        Some(Ok(json!(self.0.get::<ApprovalService>("approval")?.default_policy())))
    }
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

/// One tool or command registered through an agent's `agent.ctx`, mirrored
/// into that agent's exact scope of the native registry.
struct AgentToolRegistration {
    agent_id: String,
    dispose: Box<dyn FnOnce() + Send>,
}

type AgentToolRegistrations =
    Arc<std::sync::Mutex<std::collections::HashMap<String, AgentToolRegistration>>>;

fn dispose_agent_tools(
    registrations: &AgentToolRegistrations,
    keep: impl Fn(&AgentToolRegistration) -> bool,
) {
    let removed = {
        let mut registrations = registrations
            .lock()
            .expect("agent tool registrations poisoned");
        let ids = registrations
            .iter()
            .filter(|(_, registration)| !keep(registration))
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        ids.into_iter()
            .filter_map(|id| registrations.remove(&id))
            .collect::<Vec<_>>()
    };
    for registration in removed {
        repeat_worker_change(registration.dispose);
    }
}

/// Host owner of `agents/registerTool`, `agents/registerCommand` and their
/// removals. A registration is visible only to the named agent, executes
/// through the worker callback named by its capture, and is removed on
/// unregister, on the agent's disposal, or when the worker exits.
struct JsAgentToolServiceHandler {
    agents: LiveAgentRegistry,
    mirror: Arc<dyn dsh_cordis::js_bridge::JsToolMirror>,
    commands: Option<Arc<dyn dsh_cordis::js_bridge::JsCommandMirror>>,
    bridge: Arc<dyn dsh_cordis::js_bridge::JsBridge>,
    registrations: AgentToolRegistrations,
}

#[dsh_prelude::async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for JsAgentToolServiceHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        match service {
            "agents/registerTool" => {
                let agent_id = param_str(&params, "agentId")
                    .ok_or_else(|| "agent tool registration requires a live agent".to_owned())?;
                let agent = self
                    .agents
                    .get(&dsh_core::ids::SessionId::from(agent_id.to_owned()))
                    .filter(|agent| !agent.is_disposed())
                    .ok_or_else(|| {
                        "agent tool registration requires the exact live agent".to_owned()
                    })?;
                let mut capture: dsh_cordis::js_bridge::JsToolCapture =
                    dsh_prelude::serde_json::from_value(
                        params.get("capture").cloned().unwrap_or(Value::Null),
                    )
                    .map_err(|error| format!("invalid agent tool capture: {error}"))?;
                // The host, not the worker, names the scope.
                capture.routing_key = Some(agent.scope_key().id());
                let registration_id = capture.callback_id.clone();
                let mut registrations = self
                    .registrations
                    .lock()
                    .expect("agent tool registrations poisoned");
                if registrations.contains_key(&registration_id) {
                    return Err(format!(
                        "agent tool registration {registration_id} already exists"
                    ));
                }
                let dispose = repeat_worker_change(|| self.mirror.mirror_tool(&capture, self.bridge.clone()))?;
                registrations.insert(
                    registration_id,
                    AgentToolRegistration {
                        agent_id: agent_id.to_owned(),
                        dispose,
                    },
                );
                Ok(Some(Value::Null))
            }
            "agents/registerCommand" => {
                let agent_id = param_str(&params, "agentId").ok_or("agent command registration requires a live agent")?;
                let mut capture: dsh_cordis::js_bridge::JsCommandCapture =
                    dsh_prelude::serde_json::from_value(params.get("capture").cloned().unwrap_or(Value::Null))
                        .map_err(|error| format!("invalid agent command capture: {error}"))?;
                capture.agent_id = Some(agent_id.to_owned());
                let commands = self.commands.as_ref().ok_or("this profile has no commands")?;
                let mut registrations = self.registrations.lock().expect("agent tool registrations poisoned");
                // Its disposal, once told, takes the same lock.
                self.agents
                    .get(&dsh_core::ids::SessionId::from(agent_id.to_owned()))
                    .filter(|agent| !agent.is_disposed())
                    .ok_or("agent command registration requires the exact live agent")?;
                let dispose = repeat_worker_change(|| commands.mirror_command(&capture, self.bridge.clone()))?;
                registrations.insert(
                    capture.callback_id,
                    AgentToolRegistration { agent_id: agent_id.to_owned(), dispose },
                );
                Ok(Some(Value::Null))
            }
            "agents/unregisterTool" | "agents/unregisterCommand" => {
                let registration_id = param_str(&params, "registrationId")
                    .ok_or_else(|| "agent tool removal requires a registration id".to_owned())?;
                let removed = self
                    .registrations
                    .lock()
                    .expect("agent tool registrations poisoned")
                    .remove(registration_id);
                if let Some(registration) = removed {
                    repeat_worker_change(registration.dispose);
                }
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }

    fn worker_exited(&self) {
        dispose_agent_tools(&self.registrations, |_| false);
    }
}

/// Install the per-agent tool and command route. `bridge` must be the bridge
/// the plugin loader mirrors captures with and `mirror` the composed registry's
/// tool mirror, so mirrored tools share one `tools/pre-execute` forwarding.
pub fn install_agent_tool_bridge(
    node_bridge: &Arc<NodeJsBridge>,
    bridge: Arc<dyn dsh_cordis::js_bridge::JsBridge>,
    mirror: Arc<dyn dsh_cordis::js_bridge::JsToolMirror>,
    commands: Option<Arc<dsh_cordis::js_bridge::JsCommandMirrorService>>,
    agents: LiveAgentRegistry,
) {
    let commands = commands.map(|mirror| mirror.0.clone());
    mirror.attach_hooks(&bridge);
    node_bridge.add_host_service_handler(agent_tool_handler(bridge, mirror, commands, agents));
}

fn agent_tool_handler(
    bridge: Arc<dyn dsh_cordis::js_bridge::JsBridge>,
    mirror: Arc<dyn dsh_cordis::js_bridge::JsToolMirror>,
    commands: Option<Arc<dyn dsh_cordis::js_bridge::JsCommandMirror>>,
    agents: LiveAgentRegistry,
) -> Arc<JsAgentToolServiceHandler> {
    let registrations = AgentToolRegistrations::default();
    let owned = registrations.clone();
    agents.observe_lifecycle(move |agent, edge| {
        if edge == dsh_core_agent::AgentLifecycleEdge::Disposed {
            let id = agent.id().to_string();
            dispose_agent_tools(&owned, |registration| registration.agent_id != id);
        }
    });
    Arc::new(JsAgentToolServiceHandler {
        agents,
        mirror,
        commands,
        bridge,
        registrations,
    })
}

#[cfg(test)]
#[path = "../../../../../cordis/src/js_bridge/node_worker/tests/service_probes/subagent_provider_host.rs"]
mod subagent_provider_host;

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsHostServiceHandler, JsPluginSpec, JsToolMirror};
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::Agent;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::LiveSession;

    #[tokio::test]
    async fn changes_that_pile_up_share_one_list_and_keep_every_message() {
        let (changes, mut batches) = MirrorChanges::channel();
        let inbox = |agent: &str, message: &str| MirrorChange::Inbox(json!({"agentId": agent, "inserted": message}));
        for change in [
            inbox("chat", "first"),
            MirrorChange::Agents(Some(SessionId::from("child"))),
            MirrorChange::Subagents,
            inbox("child", "its task"),
            MirrorChange::Agents(None),
            inbox("chat", "second"),
            MirrorChange::Agents(Some(SessionId::from("other"))),
        ] {
            changes.send(change);
        }
        // Updates from a busy roster need no history while the worker isn't reading.
        for _ in 0..10_000 {
            changes.send(MirrorChange::Subagents);
            changes.send(MirrorChange::Agents(None));
        }
        assert_eq!(batches.wake.len(), 1);
        let pending = batches.recv().await.unwrap();
        assert!(pending.agents && pending.subagents);
        assert_eq!(pending.created, std::collections::HashSet::from(["child", "other"].map(str::to_owned)));
        let messages = |facts: &[Value]| facts.iter().map(|facts| facts["inserted"].clone()).collect::<Vec<_>>();
        assert_eq!(messages(&pending.inbox), ["first", "second"]);
        assert_eq!(messages(&pending.inbox_of_created), ["its task"], "the worker first hears of the child");

        changes.send(inbox("child", "after its creation was sent"));
        drop(changes);
        let pending = batches.recv().await.unwrap();
        assert_eq!(messages(&pending.inbox), ["after its creation was sent"]);
        assert!(batches.recv().await.is_none());
    }

    #[test]
    fn losing_the_mirror_reader_releases_its_pending_messages() {
        let (changes, batches) = MirrorChanges::channel();
        changes.send(MirrorChange::Inbox(json!({"agentId": "chat", "inserted": "first"})));
        assert!(!changes.pending.lock().unwrap().is_empty());
        drop(batches);
        changes.send(MirrorChange::Inbox(json!({"agentId": "chat", "inserted": "another"})));
        assert!(changes.pending.lock().unwrap().is_empty());
    }

    fn live_agent(id: &str) -> Arc<Agent> {
        let session = LiveSession::new(SessionHeader::new(SessionId::from(id), 0), Vec::new())
            .expect("live session");
        Agent::compose(session, AgentOptions::default()).expect("live agent")
    }

    /// Subagents that report while their chat works: each report goes once, not
    /// again with every later one.
    #[test]
    fn a_message_at_the_end_of_its_queue_goes_alone() {
        use dsh_core_agent::{InboxTarget, UserMessage};
        let agent = live_agent("busy-chat");
        let message = |id: &str| UserMessage::from_value(json!({ "id": id, "role": "user", "content": id })).unwrap();
        let (one, two, first) = (message("one"), message("two"), message("first"));
        agent.inbox_append(InboxTarget::NextStep, one.clone()).unwrap();
        agent.inbox_append(InboxTarget::NextStep, two.clone()).unwrap();
        assert_eq!(
            inbox_change(&agent, Some(&two)),
            json!({
                "agentId": "busy-chat",
                "inserted": two.as_value(),
                "appended": { "queue": "nextStep", "at": 1 },
            })
        );
        agent.inbox_prepend(InboxTarget::NextStep, first.clone()).unwrap();
        for (inserted, change) in [(Some(&first), inbox_change(&agent, Some(&first))), (None, inbox_change(&agent, None))] {
            assert_eq!(change, inbox_facts(&agent, inserted));
            assert_eq!(change["nextStep"].as_array().unwrap().len(), 3);
        }
    }

    /// The worker that follows a crashed one learns which events are no news. A
    /// chat opened after the crash has none of these.
    #[test]
    fn a_new_worker_is_told_what_the_ended_one_heard() {
        let agents = LiveAgentRegistry::default();
        let open = live_agent("open-chat");
        agents.register(open.clone()).unwrap();
        open.append_event("test/note", json!({})).unwrap();
        let known = open.event_count();
        assert!(known > 0);
        assert_eq!(agent_facts(&open)["heardSeq"], 0);
        remember_heard(&agents);
        open.append_event("test/note", json!({})).unwrap();
        assert_eq!(agent_facts(&open)["heardSeq"], known);
        assert_eq!(agent_facts(&live_agent("later-chat"))["heardSeq"], 0);
    }

    /// A plugin that lists the tools without an agent sees one that only some
    /// chats are offered, such as the Team board; a chat outside sees nothing.
    #[test]
    fn a_tool_of_some_chats_is_listed_without_an_agent() {
        use dsh_core_scope::units::u041a::ScopeKey;
        use dsh_core_tools::units::u022b::{ToolDefinition, ToolOutputDefinition};
        let tool = |name: &str| {
            Arc::new(ToolDefinition {
                name: name.into(),
                description: String::new(),
                parameters: Default::default(),
                defer_loading: None,
                timeout_ms: None,
                output: ToolOutputDefinition {
                    schema: json!({}),
                    render: Arc::new(|_, _| Ok(Vec::new())),
                    presentation_meta: None,
                },
                execute: Arc::new(|_, _| Box::pin(async { Ok(Value::Null) })),
                project_content: None,
                finalize_content: None,
                is_concurrency_safe: None,
                present_call: None,
                present_result: None,
            })
        };
        let registry = ToolRegistry::new();
        let preset = ScopeKey::new();
        let _kept = (
            registry.register(tool("board")).unwrap(),
            registry.register_condition("board", |_| false),
            registry.register_scoped(preset, tool("preset_only")).unwrap(),
        );
        let names = |params: Value| -> Vec<String> {
            let listed = super::super::unscoped_tools::listed(&registry, &params);
            listed.as_array().unwrap().iter().map(|row| row["name"].as_str().unwrap().to_owned()).collect()
        };
        assert_eq!(names(json!({})), ["board"]);
        assert_eq!(names(json!({ "routingKey": preset.id() })), ["board", "preset_only"]);
        assert_eq!(offered_tools(&registry, &live_agent("chat")), json!([]));
    }

    pub(in super::super) fn capture(callback_id: &str) -> Value {
        json!({
            "callbackId": callback_id,
            "routingKey": 999_999,
            "name": "computer",
            "description": "cua",
            "parameters": { "type": "object" },
            "outputSchema": {},
            "hasRender": true,
        })
    }

    fn names(tools: &ToolRegistry, agent: &Agent) -> Vec<String> {
        tools
            .definitions(Some(agent.scope_key()))
            .iter()
            .map(|definition| definition.name.clone())
            .collect()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn agent_tools_mirror_into_their_agent_scope_until_released() {
        let agents = LiveAgentRegistry::default();
        let (a, b) = (live_agent("agent-a"), live_agent("agent-b"));
        agents.register(a.clone()).unwrap();
        agents.register(b.clone()).unwrap();
        let tools = ToolRegistry::new();
        let mirror: Arc<dyn JsToolMirror> =
            dsh_core_tools::units::u022a::js_mirror::ToolRegistryMirror::new(tools.clone());
        let bridge: Arc<dyn JsBridge> = Arc::new(NodeJsBridge::default());
        let handler = agent_tool_handler(bridge, mirror, None, agents.clone());
        let register = |agent: &str, callback: &str| {
            handler.call(
                "agents/registerTool",
                json!({ "agentId": agent, "capture": capture(callback) }),
            )
        };

        register("agent-a", "tool-cb-1").await.unwrap();
        register("agent-b", "tool-cb-2").await.unwrap();
        assert_eq!(names(&tools, &a), ["computer"]);
        assert_eq!(names(&tools, &b), ["computer"]);
        assert!(tools.definitions(None).is_empty());
        assert!(register("agent-a", "tool-cb-1").await.is_err());
        assert!(register("missing", "tool-cb-3").await.is_err());

        handler
            .call(
                "agents/unregisterTool",
                json!({ "agentId": "agent-a", "registrationId": "tool-cb-1" }),
            )
            .await
            .unwrap();
        assert!(names(&tools, &a).is_empty());
        assert_eq!(names(&tools, &b), ["computer"]);

        register("agent-a", "tool-cb-4").await.unwrap();
        dispose_agent_tools(&handler.registrations, |registration| {
            registration.agent_id != "agent-b"
        });
        assert!(names(&tools, &b).is_empty());
        assert_eq!(names(&tools, &a), ["computer"]);
        handler.worker_exited();
        assert!(names(&tools, &a).is_empty());
        assert_eq!(
            handler.call("agents/unknown", json!({})).await.unwrap(),
            None
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn agent_disposal_releases_its_agent_tools() {
        let agents = LiveAgentRegistry::default();
        let agent = live_agent("agent-disposed");
        agents.register(agent.clone()).unwrap();
        let tools = ToolRegistry::new();
        let mirror: Arc<dyn JsToolMirror> =
            dsh_core_tools::units::u022a::js_mirror::ToolRegistryMirror::new(tools.clone());
        let handler = agent_tool_handler(Arc::new(NodeJsBridge::default()), mirror, None, agents.clone());
        handler
            .call(
                "agents/registerTool",
                json!({ "agentId": "agent-disposed", "capture": capture("tool-cb-1") }),
            )
            .await
            .unwrap();
        assert_eq!(names(&tools, &agent), ["computer"]);
        agents.dispose(&SessionId::from("agent-disposed"));
        assert!(names(&tools, &agent).is_empty());
    }

    #[test]
    fn an_agent_is_new_until_it_has_worked() {
        let source = |agent: &Arc<dsh_core_agent::Agent>| agent_facts(agent)["source"].clone();
        let agent = live_agent("new-chat");
        agent.append_event("team/mode", json!({ "enabled": true })).unwrap();
        assert_eq!(source(&agent), "startup");
        agent.append_event("turn/start", json!({ "turn": 1 })).unwrap();
        assert_eq!(source(&agent), "resume");
    }

    #[test]
    fn a_running_program_lends_its_mode_to_its_own_calls_only() {
        use dsh_session_session_projection::integration::SessionProjectionRuntime;

        let root = std::path::PathBuf::from("/tmp/policy-root");
        let projections = SessionProjectionRuntime::new();
        projections
            .register(dsh_sandbox_sandbox_policy::units::u106c::service::sandbox_mode_projection_definition())
            .unwrap();
        let policy =
            SandboxPolicyService::new(SandboxMode::WorkspaceWrite, root, Vec::new(), projections).unwrap();
        let (agent, other) = (live_agent("with-program"), live_agent("other-chat"));
        let program = policy.register_execution_mode(&agent.session(), 7, SandboxMode::DangerFullAccess);
        let full = Some(SandboxMode::DangerFullAccess);
        assert_eq!(policy.inherited_mode(Some(&agent), Some(7)), full);
        assert_eq!(policy.inherited_mode(Some(&agent), Some(8)), None, "another program");
        assert_eq!(policy.inherited_mode(Some(&agent), None), None, "a call of the model");
        assert_eq!(policy.inherited_mode(Some(&other), Some(7)), None, "another chat or a subagent");

        let facts = |tool: &str| tool_policy_facts(policy.resolve(Some(&agent), None).unwrap(), full, Some(tool));
        assert_eq!(facts("write")["mode"], "danger-full-access");
        assert!(facts("write").get("parentMode").is_none());
        assert_eq!(facts("workflow")["mode"], "workspace-write");
        assert_eq!(facts("workflow")["parentMode"], "danger-full-access");

        drop(program);
        assert_eq!(policy.inherited_mode(Some(&agent), Some(7)), None, "the program ended");
    }

    #[test]
    fn a_live_session_has_a_policy_outside_a_tool_call() {
        use dsh_sandbox_sandbox_policy::units::u106c::service::sandbox_mode_projection_definition;
        use dsh_session_session_projection::integration::SessionProjectionRuntime;

        let projections = SessionProjectionRuntime::new();
        projections
            .register(sandbox_mode_projection_definition())
            .unwrap();
        let root = std::path::PathBuf::from("/tmp/policy-root");
        let mode = dsh_prelude::serde_json::from_value(json!("workspace-write")).unwrap();
        let policy = SandboxPolicyService::new(mode, root, Vec::new(), projections).unwrap();
        let agents = LiveAgentRegistry::default();
        let agent = live_agent("agent-policy");
        agents.register(agent.clone()).unwrap();
        let read = |id: &str| standing_policy(&agents, &policy, &json!({ "sessionId": id }));
        let found = read("agent-policy").unwrap();
        assert_eq!(found["sessionId"], "agent-policy");
        assert_eq!(found["mode"], "workspace-write");
        assert!(read("missing").is_err());
    }

    /// A worker that exits releases every claim of the process, so the tests
    /// that stop one while another holds a claim take turns.
    pub(in super::super) static ONE_WORKER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// Answers a worker's read of a live Session's log.
    struct SessionLog(LiveAgentRegistry);

    #[dsh_prelude::async_trait]
    impl JsHostServiceHandler for SessionLog {
        async fn call(&self, _service: &str, _params: Value) -> Result<Option<Value>, String> {
            Ok(None)
        }

        fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
            (service == "sessions/events").then(|| {
                let agent = self.0.get(&SessionId::from(params["id"].as_str().unwrap())).unwrap();
                let from = params["from"].as_u64().unwrap() as usize;
                Ok(json!({ "events": agent.events()[from..] }))
            })
        }
    }

    /// A plugin reads an agent's state and queues as the original's
    /// `Agent` gives them, and its changes to the queues are the Host's.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_plugin_reads_and_changes_a_live_agent() {
        use dsh_core_agent::UserMessage;
        use std::time::Duration;

        let _turn = ONE_WORKER.lock().await;
        let directory = std::env::temp_dir().join(format!("dsh-agent-object-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let (plugin, log) = (directory.join("index.mjs"), directory.join("log"));
        let write = |created: u64| std::fs::write(
            &plugin,
            format!(
                r#"
import {{ writeFileSync }} from 'node:fs';
export const name = 'agent-probe';
export const inject = ['agents'];
const text = (message) => message.content[0].text;
export function apply(ctx) {{
  ctx.on('agent/inbox/inserted', ({{ agent, message }}) => {{
    if (text(message) !== 'look') return;
    const seen = {{}};
    try {{
      const {{ inbox, session }} = agent;
      seen.status = agent.status;
      seen.header = [session.header.createdAt === {created}, session.header.isSeeded, session.header.version > 0];
      seen.pending = inbox.hasPending;
      const other = {{ ...message, id: 'other', content: [{{ type: 'text', text: 'other' }}] }};
      inbox.append('next-step', other);
      inbox.prepend('next-turn', {{ ...other, id: 'first', content: [{{ type: 'text', text: 'first' }}] }});
      seen.replaced = [inbox.replace('other', {{ ...other, id: 'new' }}), inbox.replace('gone', other)];
      seen.after = [inbox.nextStep.map((item) => item.id), inbox.nextTurn.map(text)];
      seen.spliced = inbox.splice('next-turn', 0, 1).map(text);
      seen.removed = inbox.remove('new');
      const pick = (model) => ['model/selection', {{ provider: 'deepseek-official', model }}];
      const kinds = (events) => events.map((event) => [event.type, event.data.model, event.seq === session.eventAt(event.seq).seq]);
      const before = session.seq;
      const one = session.append(...pick('one'));
      seen.appended = [one.seq === before, one === session.eventAt(one.seq), kinds([one])[0]];
      seen.batch = [kinds(session.append([pick('two'), pick('three')])), session.append([]), session.seq - before];
      try {{ session.append([pick('four'), [7, {{}}]]); }} catch {{ seen.refused = session.seq - before; }}
      agent.cancel({{ kind: 'user' }});
      seen.cleared = agent.inbox.nextTurn.length;
    }} catch (error) {{ seen.error = String(error.stack); }}
    writeFileSync({log}, JSON.stringify(seen));
  }});
}}
"#,
                log = json!(log.to_string_lossy()),
            ),
        );
        let (subagents, agents, agent) =
            super::super::subagent_service::tests::service_with_registry(&directory.join("sessions"))
                .await;
        write(agent.header().created_at).unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        bridge.add_host_service_handler(Arc::new(SessionLog(agents.clone())));
        install_agent_plane_bridge(&bridge, agents, subagents, None, None, None, None);
        bridge
            .activate_plugin(
                &JsPluginSpec::new("row", plugin.to_string_lossy()),
                &EvalScope::default(),
            )
            .await
            .unwrap();
        for _ in 0..500 {
            if bridge.listens_to("agent/inbox/inserted") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        agent.followup(UserMessage::new_text("look", "user")).unwrap();
        let mut seen = None;
        for _ in 0..500 {
            seen = std::fs::read(&log).ok().and_then(|text| dsh_prelude::serde_json::from_slice::<Value>(&text).ok());
            if seen.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            seen.expect("the plugin saw the message"),
            json!({
                "status": "idle",
                "header": [true, false, true],
                "pending": true,
                "replaced": [true, false],
                "after": [["new"], ["first", "look"]],
                "spliced": ["first"],
                "removed": true,
                "appended": [true, true, ["model/selection", "one", true]],
                "batch": [[["model/selection", "two", true], ["model/selection", "three", true]], [], 3],
                "refused": 3,
                "cleared": 0,
            })
        );
        assert!(agent.inbox_state().next_turn.is_empty());
        bridge.shutdown().await;
        let _ = std::fs::remove_dir_all(directory);
    }

    /// A plugin's message returns with its turn open, and `whenIdle` waits for
    /// that turn even when its driver starts late.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_plugin_waits_for_the_turn_its_message_opens() {
        let _turn = ONE_WORKER.lock().await;
        for (listener, opened) in [
            ("", json!(["running", "turn/start"])),
            // The listeners of a new message hear of it before its turn starts.
            (
                "ctx.on('agent/inbox/inserted', ({ message }) => { heard.push(message.id); });",
                json!(["new", "running", "turn/start"]),
            ),
        ] {
            let mut whole = opened.clone();
            whole.as_array_mut().unwrap().extend(["turn/end".into(), "idle".into()]);
            let row = json!([true, "running", 0, opened, "idle", whole]);
            assert_eq!(own_messages(listener).await, Some(json!([row, row, row, "refused at once"])));
        }
    }

    /// What a plugin with `listener` sees of three messages it sends.
    async fn own_messages(listener: &str) -> Option<Value> {
        use std::time::Duration;

        let directory = tempfile::tempdir().unwrap();
        let (plugin, log) = (directory.path().join("index.mjs"), directory.path().join("log"));
        std::fs::write(
            &plugin,
            format!(
                r#"
import {{ writeFileSync }} from 'node:fs';
export const name = 'message-probe';
export function apply(ctx) {{
  const heard = [];
  let agent;
  ctx.on('agent/status', (told) => {{
    heard.push(told.turn === undefined ? told.status : 'a turn leaked');
    if (agent === undefined) {{ agent = told.agent; void run(); }}
  }});
  {listener}
  ctx.on('session/event', (_session, event) => {{ if (event.type.startsWith('turn/')) heard.push(event.type); }});
  async function run() {{
    const seen = [];
    try {{
      const message = () => ({{ id: 'new', role: 'user', content: [{{ type: 'text', text: 'new' }}], source: {{ kind: 'user' }} }});
      for (let sent = 0; sent < 3; sent += 1) {{
        heard.length = 0;
        const answer = agent.followup(message());
        const at = [answer === undefined, agent.status, agent.inbox.nextTurn.length, [...heard]];
        await agent.whenIdle();
        seen.push([...at, agent.status, [...heard]]);
      }}
      try {{ agent.followup({{}}); }} catch {{ seen.push('refused at once'); }}
    }} catch (error) {{ seen.push(String(error.stack)); }}
    writeFileSync({log}, JSON.stringify(seen));
  }}
}}
"#,
                log = json!(log.to_string_lossy()),
            ),
        )
        .unwrap();
        let (subagents, agents, agent) =
            super::super::subagent_service::tests::service_with_registry(&directory.path().join("sessions")).await;
        let (driven, id) = (agent.clone(), agent.id().to_string());
        agent.observe_wake(move || {
            let Some(wake) = driven.reserve_driver_wake() else { return };
            let agent = driven.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                let turn = agent.turn_boundary().last_turn + 1;
                agent.begin_driver_turn(turn).unwrap();
                drop(wake);
                agent.append_event("turn/start", json!({ "turn": turn })).unwrap();
                agent.claim_inbox(dsh_core_agent::InboxTarget::NextTurn, turn).unwrap();
                tokio::time::sleep(Duration::from_millis(20)).await;
                let end = json!({ "turn": turn, "reason": { "kind": "completed" } });
                agent.append_event("turn/end", end).unwrap();
                agent.end_driver_turn(turn);
            });
        });
        let bridge = Arc::new(NodeJsBridge::default());
        // The Host's own word of each status arrives during the next turn.
        let (statuses, mut told) = tokio::sync::mpsc::unbounded_channel::<Value>();
        let observed = Arc::downgrade(&agent);
        agent.observe_status(move |status| {
            let agent = observed.upgrade().unwrap();
            let turn = agent.active_turn().unwrap_or_else(|| agent.turn_boundary().last_turn);
            let _ = statuses.send(json!({ "status": status, "turn": turn }));
        });
        let (late, chat) = (bridge.clone(), id.clone());
        let late = tokio::spawn(async move {
            while let Some(item) = told.recv().await {
                tokio::time::sleep(Duration::from_millis(25)).await;
                let status = json!({ "name": "agent/status", "agentId": chat, "items": [item] });
                late.push_event("host/event", status).await;
            }
        });
        bridge.add_host_service_handler(Arc::new(SessionLog(agents.clone())));
        install_agent_plane_bridge(&bridge, agents, subagents, None, None, None, None);
        let row = JsPluginSpec::new("row", plugin.to_string_lossy());
        bridge.activate_plugin(&row, &EvalScope::default()).await.unwrap();
        while !listener.is_empty() && !bridge.listens_to("agent/inbox/inserted") {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let status = json!({ "name": "agent/status", "agentId": id, "items": [{ "status": "idle" }] });
        bridge.push_event("host/event", status).await;
        let mut seen = None;
        for _ in 0..500 {
            seen = std::fs::read(&log).ok().and_then(|text| dsh_prelude::serde_json::from_slice::<Value>(&text).ok());
            if seen.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        late.abort();
        bridge.shutdown().await;
        seen
    }

    /// The first event of a chat can arrive before the roster with its facts.
    #[tokio::test]
    async fn an_early_event_shows_plugins_a_complete_agent() {
        use std::time::Duration;

        let _turn = ONE_WORKER.lock().await;
        let directory = tempfile::tempdir().unwrap();
        let (plugin, log) = (directory.path().join("index.mjs"), directory.path().join("log"));
        std::fs::write(
            &plugin,
            format!(
                "import {{ writeFileSync }} from 'node:fs';\nexport function apply(ctx) {{\n  ctx.on('agent/status', ({{ agent }}) => {{\n    const {{ createdAt, cwd }} = agent.session.header;\n    writeFileSync({}, JSON.stringify([agent.id, createdAt ?? null, cwd ?? null]));\n  }});\n}}\n",
                json!(log.to_string_lossy()),
            ),
        )
        .unwrap();
        let (subagents, agents, _parent) =
            super::super::subagent_service::tests::service_with_registry(&directory.path().join("sessions")).await;
        let bridge = Arc::new(NodeJsBridge::default());
        install_agent_plane_bridge(&bridge, agents.clone(), subagents, None, None, None, None);
        let row = JsPluginSpec::new("row", plugin.to_string_lossy());
        bridge.activate_plugin(&row, &EvalScope::default()).await.unwrap();

        let mut header = SessionHeader::new(SessionId::from("late"), 7);
        header.cwd = Some("/project".into());
        let session = LiveSession::new(header, Vec::new()).unwrap();
        let _agent = agents.activate(session, AgentOptions::default()).unwrap();
        // The roster is sent by a task that has not run yet.
        let status = json!({ "name": "agent/status", "agentId": "late", "items": [{ "status": "running" }] });
        bridge.push_event("host/event", status).await;
        let mut seen = None;
        for _ in 0..500 {
            seen = std::fs::read(&log).ok().and_then(|text| dsh_prelude::serde_json::from_slice::<Value>(&text).ok());
            if seen.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        bridge.shutdown().await;
        assert_eq!(seen, Some(json!(["late", 7, "/project"])));
    }

    /// Changes of an inbox in quick succession reach plugins in order, so the
    /// inbox they read afterwards is the agent's.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn plugins_hear_inbox_changes_in_order() {
        use dsh_core_agent::UserMessage;
        use std::time::Duration;

        let _turn = ONE_WORKER.lock().await;
        let directory = tempfile::tempdir().unwrap();
        let (plugin, log) = (directory.path().join("index.mjs"), directory.path().join("log"));
        std::fs::write(
            &plugin,
            format!(
                r#"
import {{ writeFileSync }} from 'node:fs';
const heard = new Set();
export function apply(ctx) {{
  ctx.on('agent/inbox/inserted', ({{ agent }}) => {{ heard.add(agent); }});
  ctx.on('agent/status', () => {{
    const left = [...heard].filter((agent) => agent.inbox.nextStep.length > 0);
    writeFileSync({log}, JSON.stringify([heard.size, left.length]));
  }});
}}
"#,
                log = json!(log.to_string_lossy()),
            ),
        )
        .unwrap();
        let (subagents, agents, _parent) =
            super::super::subagent_service::tests::service_with_registry(&directory.path().join("sessions")).await;
        let bridge = Arc::new(NodeJsBridge::default());
        install_agent_plane_bridge(&bridge, agents.clone(), subagents, None, None, None, None);
        let row = JsPluginSpec::new("row", plugin.to_string_lossy());
        bridge.activate_plugin(&row, &EvalScope::default()).await.unwrap();
        // Within a task of the runtime, as a turn changes it: of two tasks
        // spawned there in a row, the second one runs first.
        for index in 0..100 {
            let id = SessionId::from(format!("busy-{index}"));
            let session = LiveSession::new(SessionHeader::new(id, 7), Vec::new()).unwrap();
            let agent = agents.activate(session, AgentOptions::default()).unwrap();
            tokio::spawn(async move {
                agent.inject(UserMessage::new_text("in and out", "user")).unwrap();
                agent.clear_inbox().unwrap();
            })
            .await
            .unwrap();
        }
        let expected = json!([100, 0]);
        let mut seen = None;
        // All of them arrive; a busy computer takes its time.
        for _ in 0..1000 {
            let status = json!({ "name": "agent/status", "agentId": "busy-0", "items": [{ "status": "idle" }] });
            bridge.push_event("host/event", status).await;
            tokio::time::sleep(Duration::from_millis(30)).await;
            seen = std::fs::read(&log).ok().and_then(|text| dsh_prelude::serde_json::from_slice::<Value>(&text).ok());
            if seen.as_ref() == Some(&expected) {
                break;
            }
        }
        bridge.shutdown().await;
        assert_eq!(seen, Some(expected));
    }

    /// A listener of `agent/inbox/inserted` can hold the turn its message
    /// opens; the other messages start theirs at once.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_plugin_holds_the_turn_of_an_entering_message() {
        use dsh_core_agent::{CancelCause, UserMessage};
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;

        let _turn = ONE_WORKER.lock().await;
        let directory = std::env::temp_dir().join(format!("dsh-hold-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let (plugin, log) = (directory.join("index.mjs"), directory.join("log"));
        std::fs::write(
            &plugin,
            format!(
                r#"
import {{ appendFileSync, existsSync }} from 'node:fs';
const log = {log};
const note = (line) => appendFileSync(log, line + '\n');
export const name = 'hold-probe';
export function apply(ctx) {{
  ctx.on('agent/inbox/inserted', ({{ agent, message }}) => {{
    const text = message.content[0].text;
    note('inserted ' + text);
    if (text === 'pass') return;
    void agent.runMaintenance(async (signal) => {{
      try {{ agent.runMaintenance(async () => {{}}); note('claimed twice'); }} catch {{ note('busy'); }}
      while (!existsSync(log + '.go') && !signal.aborted) await new Promise((done) => setTimeout(done, 10));
      if (!signal.aborted) {{
        const event = agent.session.append('workspace-root/change', {{ cwd: '/elsewhere' }});
        note('appended ' + (agent.session.events.at(-1) === event && event.data.cwd));
      }}
      note(signal.aborted ? 'aborted ' + signal.reason.kind : 'released');
    }});
  }});
}}
"#,
                log = json!(log.to_string_lossy()),
            ),
        )
        .unwrap();

        let (subagents, agents, agent) =
            super::super::subagent_service::tests::service_with_registry(&directory.join("sessions"))
                .await;
        let bridge = Arc::new(NodeJsBridge::default());
        install_agent_plane_bridge(
            &bridge,
            agents,
            subagents,
            None,
            None,
            None,
            None,
        );
        bridge
            .activate_plugin(
                &JsPluginSpec::new("row", plugin.to_string_lossy()),
                &EvalScope::default(),
            )
            .await
            .unwrap();
        let wakes = Arc::new(AtomicUsize::new(0));
        let seen = wakes.clone();
        agent.observe_wake(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
        let send = |text: &str| agent.followup(UserMessage::new_text(text, "user")).unwrap();
        let wait = async |what: &str, ready: &dyn Fn() -> bool| {
            for _ in 0..500 {
                if ready() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("timed out: {what}");
        };
        let logged = |line: &str| {
            std::fs::read_to_string(&log).is_ok_and(|text| text.lines().any(|found| found == line))
        };
        wait("the listener is reported", &|| {
            bridge.listens_to("agent/inbox/inserted")
        })
        .await;

        send("pass");
        wait("an unclaimed message wakes", &|| wakes.load(Ordering::SeqCst) == 1).await;

        send("hold");
        wait("the job runs", &|| logged("busy")).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        std::fs::write(directory.join("log.go"), "").unwrap();
        wait("the released message wakes", &|| wakes.load(Ordering::SeqCst) == 2).await;

        // A job writes to the chat outside any step, as `session.append` allows.
        assert!(logged("appended /elsewhere"));
        assert!(agent.events().iter().any(|event| event.kind == "workspace-root/change"));
        std::fs::remove_file(directory.join("log.go")).unwrap();
        send("stop");
        wait("the job runs again", &|| logged("inserted stop")).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        agent.cancel(CancelCause::User, false).unwrap();
        wait("the job sees the cancel", &|| logged("aborted user")).await;
        tokio::time::timeout(Duration::from_secs(5), agent.when_idle())
            .await
            .unwrap();
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
        assert!(!logged("claimed twice"));
        bridge.shutdown().await.unwrap();
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// The plugins hear both events of a wait, in order and with one id.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn plugins_hear_when_a_chat_waits_for_the_user() {
        use std::time::Duration;

        let _turn = ONE_WORKER.lock().await;
        let directory = tempfile::tempdir().unwrap();
        let (plugin, log) = (directory.path().join("index.mjs"), directory.path().join("log"));
        std::fs::write(
            &plugin,
            format!(
                r#"
import {{ writeFileSync }} from 'node:fs';
const heard = [];
export function apply(ctx) {{
  for (const name of ['agent/paused', 'agent/resumed']) {{
    ctx.on(name, ({{ agent, id, cancelled }}) => {{
      heard.push([name, agent.id, id, cancelled ?? null]);
      writeFileSync({log}, JSON.stringify(heard));
    }});
  }}
}}
"#,
                log = json!(log.to_string_lossy()),
            ),
        )
        .unwrap();
        let (subagents, agents, _parent) =
            super::super::subagent_service::tests::service_with_registry(&directory.path().join("sessions")).await;
        let bridge = Arc::new(NodeJsBridge::default());
        let approval = Arc::new(ApprovalService::default());
        install_agent_plane_bridge(&bridge, agents, subagents, None, None, None, Some(approval.clone()));
        let row = JsPluginSpec::new("row", plugin.to_string_lossy());
        bridge.activate_plugin(&row, &EvalScope::default()).await.unwrap();
        for _ in 0..1000 {
            if bridge.listens_to("agent/resumed") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        approval.waiting(Some("first".into())).unwrap().over(false);
        drop(approval.waiting(Some("second".into())));
        let mut seen = Vec::new();
        for _ in 0..1000 {
            seen = std::fs::read(&log)
                .ok()
                .and_then(|text| dsh_prelude::serde_json::from_slice::<Vec<Value>>(&text).ok())
                .unwrap_or_default();
            if seen.len() == 4 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        bridge.shutdown().await;
        assert_eq!(seen.len(), 4, "{seen:?}");
        for (at, name, chat, cancelled) in [
            (0, "agent/paused", "first", Value::Null),
            (1, "agent/resumed", "first", Value::Null),
            (2, "agent/paused", "second", Value::Null),
            (3, "agent/resumed", "second", json!(true)),
        ] {
            assert_eq!(seen[at], json!([name, chat, seen[at / 2 * 2][2], cancelled]));
        }
        assert_ne!(seen[0][2], seen[2][2]);
    }
}
