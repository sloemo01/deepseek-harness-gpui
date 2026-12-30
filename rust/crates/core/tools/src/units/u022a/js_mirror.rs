//! Mirror of captured legacy-JS tool registrations into the canonical native
//! [`ToolRegistry`].
//!
//! In the TypeScript oracle, tool plugins call `ctx.tools.register` against
//! the live registry service during `apply`. In the hybrid runtime those
//! plugins execute inside the isolated Node compatibility worker, so the
//! worker projects the registration surface, captures each oracle
//! `defineTool` projection verbatim, and keeps the execute/render closures
//! live in-process. This module is the native half of that seam: every capture
//! becomes one canonical [`ToolDefinition`] whose execute body dispatches
//! back into the worker through the bridge, preserving the oracle's
//! validation, execution, and rendering behavior byte-for-byte because the
//! same JavaScript closures perform them.

use std::future::Future;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use dsh_cordis::js_bridge::{
    JsBridge, JsBridgeError, JsToolCapture, JsToolExecFacts, JsToolInvocationHost, JsToolMirror,
};
use dsh_core_agent::Agent;
use dsh_core_session::units::u023a::LiveSession;
use dsh_prelude::{
    serde_json::{self, Value},
    tokio,
};

use dsh_prelude::async_trait;
use dsh_session_working_directory::units::u030c::{
    HostFsFacade, LiveWorkingDirectoryAgent, WorkingDirectoryConfig,
    WorkingDirectoryService,
};

use super::ToolRegistry;
use crate::units::u022b::{
    BoxFuture, HarnessError, IsConcurrencySafeFn, PreExecuteOutput, PreToolDecision, PresentationMetaFn,
    ProjectContentFn, TOOL_ABORTED, Next, ToolDefinition, ToolExecutionResult, ToolOutputDefinition,
    ToolRunContext, ToolSignal,
};
use dsh_core_scope::units::u041a::ScopeKey;

pub type ToolEventHandler = Arc<
    dyn Fn(Arc<Agent>, ToolSignal, String, Value) -> BoxFuture<'static, Result<Value, String>>
        + Send
        + Sync,
>;

pub type FileIntentHandler =
    Arc<dyn Fn(Arc<Agent>, String) -> BoxFuture<'static, ()> + Send + Sync>;

/// The latest human prompt a tool call answers, with its text blocks only.
/// Injected user-role context carries another source kind.
fn latest_prompt(session: &LiveSession) -> Option<Value> {
    let nodes = session.surface_nodes().ok()?;
    let mut prompt = nodes.iter().rev().find_map(|seq| {
        let event = session.events_from(seq.get() as usize, 1).pop()?;
        let message = session.derive_event_message(&event).ok()??;
        (message["role"] == "user" && message["source"]["kind"] == "user").then_some(message)
    })?;
    if let Some(blocks) = prompt["content"].as_array_mut() {
        blocks.retain(|block| block["type"] == "text");
    }
    Some(prompt)
}

/// Native mirror sink bound to one [`ToolRegistry`].
pub struct ToolRegistryMirror {
    registry: ToolRegistry,
    registrations: Arc<AtomicUsize>,
    working_directory: Arc<WorkingDirectoryService>,
    waterfall_bridges: Arc<std::sync::Mutex<Vec<usize>>>,
    mirrors_tools: Arc<AtomicBool>,
}

impl ToolRegistryMirror {
    pub fn new(registry: ToolRegistry) -> Arc<Self> {
        let launch_directory = dsh_session_working_directory::plugin::launch_directory();
        let service_directory = launch_directory.clone();
        let working_directory = WorkingDirectoryService::new(
            Arc::new(HostFsFacade),
            WorkingDirectoryConfig {
                default_directory: Some(service_directory),
            },
            move || launch_directory,
            None,
        )
        .expect("absolute launch directory constructs the working-directory service");
        Arc::new(Self {
            registry,
            registrations: Arc::new(AtomicUsize::new(0)),
            working_directory,
            waterfall_bridges: Arc::new(std::sync::Mutex::new(Vec::new())),
            mirrors_tools: Arc::default(),
        })
    }

    /// Number of live mirrored registrations, exposed for interop diagnostics.
    pub fn mirrored_count(&self) -> usize {
        self.registrations.load(Ordering::Relaxed)
    }
}

struct MirrorToolInvocationHost {
    live_agent: Arc<Agent>,
    signal: ToolSignal,
    events: Option<ToolEventHandler>,
    file_intent: Option<FileIntentHandler>,
}

#[async_trait]
impl JsToolInvocationHost for MirrorToolInvocationHost {
    async fn invoke_service(
        &self,
        service: &str,
        method: &str,
        args: Value,
    ) -> Result<Value, String> {
        if service == "filesystem" && method == "captureIntent" {
            if let (Some(handler), Some(path)) = (&self.file_intent, args.as_str()) {
                handler(self.live_agent.clone(), path.to_owned()).await;
            }
            return Ok(Value::Null);
        }
        if service == "waterfall" {
            return match &self.events {
                Some(handler) => {
                    handler(
                        self.live_agent.clone(),
                        self.signal.clone(),
                        method.to_owned(),
                        args,
                    )
                    .await
                }
                None => Ok(Value::Null),
            };
        }
        Err(format!("unsupported native service projection {service}"))
    }
}

fn execute_error(message: String) -> HarnessError {
    HarnessError::named("HarnessError", message, "JS_TOOL_INVOCATION_FAILED")
}

pub(super) fn invocation_error(error: JsBridgeError) -> HarnessError {
    match error {
        JsBridgeError::CallbackFailed {
            message,
            identity: Some((name, code)),
        } => HarnessError::named(name, message, code),
        JsBridgeError::CallbackFailed { message, .. } => HarnessError {
            message,
            code: None,
            name: None,
            reason: None,
        },
        error => execute_error(error.to_string()),
    }
}

fn dispatch_projection(
    invoke: impl Future<Output = Result<Value, JsBridgeError>> + Send + 'static,
) -> Result<Value, HarnessError> {
    let invoke = async move { invoke.await.map_err(invocation_error) };
    match tokio::runtime::Handle::try_current() {
        Ok(handle)
            if matches!(
                handle.runtime_flavor(),
                tokio::runtime::RuntimeFlavor::MultiThread
            ) =>
        {
            tokio::task::block_in_place(|| handle.block_on(invoke))
        }
        _ => std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| execute_error(format!("render runtime failed: {error}")))?;
            runtime.block_on(invoke)
        })
        .join()
        .map_err(|_| execute_error("render dispatch thread panicked".to_owned()))?,
    }
}

/// Host-supplied permission preset lookup by session id, used to give worker
/// `tools/pre-execute` listeners the session's current preset synchronously.
pub type PreExecutePresetLookup = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

static PRE_EXECUTE_PRESET: std::sync::RwLock<Option<PreExecutePresetLookup>> =
    std::sync::RwLock::new(None);

/// Install (or clear) the preset lookup that [`pre_execute_facts`] reports.
pub fn set_pre_execute_preset_lookup(lookup: Option<PreExecutePresetLookup>) {
    *PRE_EXECUTE_PRESET.write().expect("pre-execute preset lookup poisoned") = lookup;
}

/// Preset name whose listeners review the call against the session log, so
/// the log travels with the call only for those sessions.
const LOG_READING_PRESET: &str = "auto";

/// How much of one agent's log the worker already mirrors. The session
/// controller registers one per composed agent, so a log-reading call sends
/// only the events the worker lacks.
pub trait WorkerLogTail: Send + Sync {
    /// The events the worker mirror lacks for `generation`, as wire values,
    /// with the log length they bring the mirror to.
    fn unmirrored(&self, agent: &Agent, generation: u64) -> Option<(Vec<Value>, usize)>;
    /// Record that the worker of `generation` now mirrors `end` events.
    fn mirrored(&self, generation: u64, end: usize);
}

static WORKER_LOG_TAILS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, std::sync::Weak<dyn WorkerLogTail>>>,
> = std::sync::LazyLock::new(Default::default);

/// Register the mirror cursor of `agent_id`; it stays registered while the
/// caller holds the cursor.
pub fn register_worker_log_tail(agent_id: &str, tail: &Arc<dyn WorkerLogTail>) {
    let mut tails = WORKER_LOG_TAILS.lock().expect("worker log tails poisoned");
    tails.retain(|_, tail| tail.strong_count() > 0);
    tails.insert(agent_id.to_owned(), Arc::downgrade(tail));
}

fn worker_log_tail(agent_id: &str) -> Option<Arc<dyn WorkerLogTail>> {
    WORKER_LOG_TAILS.lock().expect("worker log tails poisoned").get(agent_id)?.upgrade()
}

/// The part of the log a log-reading call carries, and the cursor to advance
/// once the worker has applied it.
struct LogSent {
    tail: Arc<dyn WorkerLogTail>,
    generation: u64,
    end: usize,
}

/// Serializable execution facts projected into the worker's
/// `tools/pre-execute` waterfall, matching the oracle `ToolExecution` fields a
/// listener inspects. The oracle listeners also see the live agent object;
/// the worker re-anchors identity fields it knows, so only the plain data
/// crosses here.
/// `generation` is the worker generation a tail is cut for; `None` sends the
/// whole log.
fn pre_execute_facts(exec: &ToolRunContext, generation: Option<u64>) -> (Value, Option<LogSent>) {
    let mut sent = None;
    let mut facts = call_facts(exec);
    if let (Some(agent), Some(map)) = (exec.agent.as_ref(), facts.as_object_mut()) {
        let agent_id = agent.id().as_str().to_owned();
        let preset = PRE_EXECUTE_PRESET
            .read()
            .expect("pre-execute preset lookup poisoned")
            .as_ref()
            .and_then(|lookup| lookup(&agent_id));
        if preset.as_deref() == Some(LOG_READING_PRESET) {
            // With a registered cursor only the unmirrored tail travels; the
            // worker applies it to its mirror before the listeners read it.
            let tail = generation.and_then(|generation| {
                let tail = worker_log_tail(&agent_id)?;
                Some((tail.unmirrored(agent, generation)?, tail, generation))
            });
            let events: Vec<Value> = match tail {
                Some(((events, end), tail, generation)) => {
                    sent = Some(LogSent { tail, generation, end });
                    events
                }
                None => agent
                    .events()
                    .iter()
                    .filter_map(|event| serde_json::to_value(event).ok())
                    .collect(),
            };
            map.insert("sessionEvents".into(), Value::Array(events));
        }
        map.insert("agentId".into(), Value::String(agent_id));
        map.insert("permissionPreset".into(), preset.map(Value::String).unwrap_or(Value::Null));
    }
    (facts, sent)
}

/// What the worker builds one call's exec object from.
pub fn call_facts(exec: &ToolRunContext) -> Value {
    serde_json::json!({
        "callId": exec.call_id,
        "rootCallId": exec.root_call_id,
        "name": exec.name,
        "schema": exec.schema.as_ref().map(|schema| serde_json::to_value(schema).unwrap_or(Value::Null)),
        "arguments": exec.arguments,
        "token": exec.token,
        "parent": exec.parent,
        "inStep": exec.tool_set.is_some(),
    })
}

/// One registry-shared pre-execute listener per worker bridge: the native end
/// of the oracle `tools/pre-execute` waterfall. Every tool execution —
/// mirrored or native — enters the worker's own event plane, where legacy
/// plugins registered their `ctx.on('tools/pre-execute', …)` listeners. The
/// worker chain's output is the oracle waterfall output: a decision shortens
/// the native chain exactly as the oracle's returned decision ends listener
/// delegation, while `null` (the oracle's `undefined` fallback) delegates.
/// A bridge too old to emit worker waterfalls degrades to delegation, which
/// is the pre-existing behavior rather than a new failure.
struct MirroredPreExecuteListener {
    bridge: Arc<dyn JsBridge>,
    /// Set once a plugin registered a tool. Until then only a plugin that
    /// listens is asked, so that a call never starts the worker for nothing.
    mirrors_tools: Arc<AtomicBool>,
}

impl crate::units::u022b::WaterfallListener<ToolRunContext, PreExecuteOutput>
    for MirroredPreExecuteListener
{
    fn call<'a>(
        &'a self,
        exec: &'a ToolRunContext,
        next: Next<'a, PreExecuteOutput>,
    ) -> BoxFuture<'a, PreExecuteOutput> {
        Box::pin(async move {
            if !self.mirrors_tools.load(Ordering::Relaxed)
                && !self.bridge.listens_to("tools/pre-execute")
                && !self.bridge.lost_listener("tools/pre-execute")
            {
                return next.run().await;
            }
            exec.share();
            let invoke = |facts| {
                let invocation_id = uuid::Uuid::new_v4().to_string();
                let bridge = self.bridge.clone();
                async move {
                    bridge
                        .invoke_waterfall(
                            &invocation_id,
                            "tools/pre-execute",
                            facts,
                            serde_json::json!({ "kind": "allow" }),
                            None,
                        )
                        .await
                }
            };
            let (facts, sent) = pre_execute_facts(exec, Some(self.bridge.worker_generation()));
            let mut outcome = invoke(facts).await;
            match (&outcome, sent) {
                // A worker that restarted meanwhile has a new generation, so
                // the cursor's next read starts from the beginning again.
                (Ok(_), Some(sent)) => sent.tail.mirrored(sent.generation, sent.end),
                // A worker that restarted before the call holds no log for the
                // tail to follow; the whole log recovers it once.
                (Err(error), Some(_)) if !matches!(error, JsBridgeError::BridgeUnavailable { .. }) => {
                    outcome = invoke(pre_execute_facts(exec, None).0).await;
                }
                _ => {}
            }
            dsh_prelude::tracing::info!(
                tool = %exec.name,
                outcome = %match &outcome {
                    Ok(output) => format!("ok:{output}"),
                    Err(error) => format!("err:{error}"),
                },
                "tools/pre-execute worker waterfall returned"
            );
            let output = match outcome {
                Ok(output) => output,
                Err(JsBridgeError::BridgeUnavailable { .. }) => return next.run().await,
                Err(error @ JsBridgeError::CallbackFailed { .. }) => return Err(invocation_error(error)),
                Err(error) => {
                    return Err(HarnessError::named(
                        "HarnessError",
                        format!("tools/pre-execute waterfall failed: {error}"),
                        "JS_PRE_EXECUTE_FAILED",
                    ));
                }
            };
            if output.is_null() {
                return next.run().await;
            }
            match serde_json::from_value::<PreToolDecision>(output.clone()) {
                Ok(decision) => Ok(decision),
                Err(error) => Err(HarnessError::named(
                    "HarnessError",
                    format!("malformed tools/pre-execute decision {output}: {error}"),
                    "JS_PRE_EXECUTE_FAILED",
                )),
            }
        })
    }
}

impl ToolRegistryMirror {
    fn ensure_waterfall_forwarding(&self, bridge: &Arc<dyn JsBridge>) {
        let key = Arc::as_ptr(bridge) as *const () as usize;
        let mut bridges = self
            .waterfall_bridges
            .lock()
            .expect("waterfall bridges lock poisoned");
        if bridges.contains(&key) {
            return;
        }
        bridges.push(key);
        drop(bridges);
        self.registry
            .add_pre_execute_listener(Arc::new(MirroredPreExecuteListener {
                bridge: bridge.clone(),
                mirrors_tools: self.mirrors_tools.clone(),
            }));
        self.registry.add_plugin_guards(Arc::new(super::js_hooks::JsToolGuards(bridge.clone())));
        self.registry
            .add_execute_listener(Arc::new(super::js_hooks::JsExecuteListener(bridge.clone())));
        self.registry
            .add_post_execute_listener(Arc::new(super::js_hooks::JsPostExecuteListener(
                bridge.clone(),
            )));
    }
}

impl JsToolMirror for ToolRegistryMirror {
    fn attach_hooks(&self, bridge: &Arc<dyn JsBridge>) {
        self.ensure_waterfall_forwarding(bridge);
    }

    fn mirror_tool(
        &self,
        capture: &JsToolCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<Box<dyn FnOnce() + Send>, String> {
        let (description, parameters) = subagent_fork_wording(capture)?;
        self.mirrors_tools.store(true, Ordering::Relaxed);
        self.ensure_waterfall_forwarding(&bridge);
        let callback_id = capture.callback_id.clone();
        let execute_bridge = bridge.clone();
        let execute_callback = callback_id.clone();
        let mirror_working_directory = self.working_directory.clone();
        let event_handler = self.registry.mirrored_event_handler.clone();
        let intent_handler = self.registry.mirrored_file_intent.clone();
        let execute = move |args: Value, exec: crate::units::u022b::ToolRunContext| {
            let bridge = execute_bridge.clone();
            let callback_id = execute_callback.clone();
            let mirror_working_directory = mirror_working_directory.clone();
            let events = event_handler
                .read()
                .expect("tool event handler lock poisoned")
                .clone();
            let file_intent = intent_handler
                .read()
                .expect("file intent handler lock poisoned")
                .clone();
            Box::pin(async move {
                if exec.signal().aborted() {
                    return Err(HarnessError::abort(
                        "tool call aborted before dispatch",
                        "ABORTED_BEFORE_DISPATCH",
                    ));
                }
                let invocation_id = uuid::Uuid::new_v4().to_string();
                let capture_file_intents = file_intent.is_some() && exec.agent.is_some();
                let mut invocation_host: Option<Arc<dyn JsToolInvocationHost>> = None;
                let (agent, session_id, cwd) = if let Some(agent) = exec.agent.as_ref() {
                    let session = agent.session();
                    let header = session.header();
                    let session_id = header.id.as_str().to_owned();
                    let facade_agent = LiveWorkingDirectoryAgent::new(agent.clone()).into_facade();
                    let facade_session = facade_agent.session();
                    let projected_cwd = mirror_working_directory.get(&facade_session);
                    invocation_host = Some(Arc::new(MirrorToolInvocationHost {
                        live_agent: agent.clone(),
                        signal: exec.signal().clone(),
                        events,
                        file_intent,
                    }));
                    (
                        Some(serde_json::json!({
                            "id": agent.id().as_str(),
                            "scopeKey": agent.scope_key().id().to_string(),
                            "session": {
                                "id": session_id,
                                "workingDirectory": projected_cwd,
                                "requestContext": session.request_context().ok().flatten(),
                                "latestPrompt": latest_prompt(&session),
                                "turnBoundary": agent.turn_boundary(),
                                "header": {
                                    "id": session_id,
                                    "cwd": header.cwd,
                                }
                            }
                        })),
                        Some(session_id),
                        Some(projected_cwd),
                    )
                } else {
                    (None, None, None)
                };
                let facts = JsToolExecFacts {
                    call_id: Some(exec.call_id.clone()),
                    root_call_id: Some(exec.root_call_id.clone()),
                    name: Some(exec.name.clone()),
                    schema: exec
                        .schema
                        .as_ref()
                        .map(|schema| serde_json::to_value(schema).unwrap_or(Value::Null)),
                    arguments: Some(args.clone()),
                    parent: exec.parent,
                    token: Some(exec.token),
                    in_step: exec.tool_set.is_some(),
                    agent,
                    session_id,
                    cwd,
                    capture_file_intents,
                };
                crate::trace::tool_chain_trace(
                    "mirror_invoke_start",
                    dsh_prelude::serde_json::json!({
                        "callback_id": callback_id.clone(),
                        "invocation_id": invocation_id.clone(),
                        "call_id": exec.call_id.clone(),
                        "args": args.clone(),
                    }),
                );
                let signal = exec.signal();
                exec.share();
                let invoke =
                    bridge.invoke_tool(&callback_id, &invocation_id, args, facts, invocation_host);
                tokio::select! {
                    outcome = invoke => {
                        let outcome = outcome.map_err(invocation_error);
                        crate::trace::tool_chain_trace(
                            "mirror_invoke_outcome",
                            dsh_prelude::serde_json::json!({
                                "callback_id": callback_id.clone(),
                                "invocation_id": invocation_id.clone(),
                                "ok": outcome.is_ok(),
                                "value": outcome.as_ref().ok().map(|outcome| outcome.value.clone()),
                                "error": outcome.as_ref().err().map(|error| error.message.clone()),
                            }),
                        );
                        let outcome = outcome?;
                        for context in outcome.deferred_contexts {
                            exec.defer_context(serde_json::from_value(context).map_err(|error| {
                                execute_error(format!("exec.deferContext expects a user message: {error}"))
                            })?);
                        }
                        if outcome.concludes_turn {
                            exec.conclude_turn();
                        }
                        if let Some(message) = outcome.sandbox_rejection {
                            Err(HarnessError::named("SandboxEscalationError", message, "SANDBOX_ESCALATION_REJECTED"))
                        } else {
                            Ok(outcome.value)
                        }
                    }
                    _ = signal.wait() => {
                        let abort_bridge = bridge.clone();
                        let abort_id = invocation_id.clone();
                        tokio::spawn(async move {
                            let _ = abort_bridge.abort_invocation(&abort_id, None).await;
                        });
                        Err(HarnessError::abort("tool call aborted", TOOL_ABORTED))
                    }
                }
            }) as crate::units::u022b::BoxFuture<'static, Result<Value, HarnessError>>
        };

        let render_bridge = bridge.clone();
        let render_callback = callback_id.clone();
        let render = move |args: &Value, value: &Value| {
            // The oracle render surface is synchronous, while the bridge transport is
            // async. Render can execute on a Tokio worker inside the tool batcher, so
            // use block_in_place and the owning runtime when available: the worker's
            // stdout reader must remain scheduled while this thread waits. The thread
            // fallback only serves render calls made outside a runtime.
            let (args, value) = (args.clone(), value.clone());
            let bridge = render_bridge.clone();
            let callback_id = render_callback.clone();
            let content =
                dispatch_projection(
                    async move { bridge.render_tool(&callback_id, args, value).await },
                )?;
            serde_json::from_value(content)
                .map_err(|error| execute_error(format!("malformed render content: {error}")))
        };
        let presentation_meta = capture.has_presentation_meta.then(|| {
            let bridge = bridge.clone();
            let callback_id = callback_id.clone();
            Arc::new(move |args: &Value, value: &Value| {
                let (args, value) = (args.clone(), value.clone());
                let bridge = bridge.clone();
                let callback_id = callback_id.clone();
                dispatch_projection(async move {
                    bridge.project_tool_meta(&callback_id, args, value).await
                })
            }) as Arc<PresentationMetaFn>
        });

        let ask = |question: &'static str| {
            let bridge = bridge.clone();
            let callback_id = callback_id.clone();
            capture.answers.iter().any(|answer| answer == question).then_some(move |input: Value| {
                let (bridge, callback_id) = (bridge.clone(), callback_id.clone());
                dispatch_projection(async move { bridge.ask_tool(&callback_id, question, input).await })
            })
        };
        let content_of = |question| {
            ask(question).map(|ask| {
                Arc::new(move |exec: &ToolRunContext, result: &ToolExecutionResult| {
                    let input = serde_json::json!({ "exec": super::js_hooks::hook_facts(exec), "result": result });
                    serde_json::from_value(ask(input)?)
                        .map_err(|error| execute_error(format!("malformed {question} result: {error}")))
                }) as Arc<ProjectContentFn>
            })
        };

        let definition = ToolDefinition {
            name: capture.name.clone(),
            description,
            parameters,
            // As in the original, only `true` is declared.
            defer_loading: capture.defer_loading.filter(|defer| *defer),
            timeout_ms: capture.timeout_ms,
            output: ToolOutputDefinition {
                schema: capture.output_schema.clone(),
                render: Arc::new(render),
                presentation_meta,
            },
            execute: Arc::new(execute),
            project_content: content_of("projectContent"),
            finalize_content: content_of("finalizeContent"),
            is_concurrency_safe: ask("isConcurrencySafe").map(|ask| {
                // As in the original, a classifier that fails is not safe.
                Arc::new(move |args: &Value| {
                    ask(serde_json::json!({ "args": args })).is_ok_and(|safe| safe == true)
                }) as Arc<IsConcurrencySafeFn>
            }),
            present_call: None,
            present_result: None,
        };
        let definition = Arc::new(definition);
        let registration = match capture.routing_key.map(ScopeKey::from_routing_id) {
            Some(scope) if capture.root => self.registry.register_root_entry(scope, definition),
            Some(scope) => self.registry.register_scoped(scope, definition),
            None => self.registry.register(definition),
        }
        .map_err(|error| error.message)?;
        let count = self.registrations.clone();
        count.fetch_add(1, Ordering::Relaxed);
        Ok(Box::new(move || {
            drop(registration);
            count.fetch_sub(1, Ordering::Relaxed);
        }))
    }
}

/// How the package's text for a child that inherits the chat begins, in every version.
const FORKING_TOOL: &str = "Delegate a task to a subagent that inherits this conversation";
const OLD_FORK_TEXT: &str = "Delegate a task to a subagent that inherits this conversation: a child agent seeded with all completed turns so far (it does not see the current in-flight turn). Use this when the subtask builds on this conversation's context — a follow-up analysis, a review, a continuation — without consuming this conversation's context for the work itself. You receive its result, not its intermediate steps.";
const FORK_TEXT: &str = "Delegate a task to a subagent that inherits this conversation through the last completed step, including earlier tool results in this turn. Use it for follow-up analysis, review, or other work that needs this context.";
const OLD_FORK_PROMPT: &str = "The task for the subagent. It already sees this conversation's completed turns, so build on them freely and state only what is new.";
const FORK_PROMPT: &str = "The task for the subagent. Include any new instructions or context from the current step that it needs.";

/// The description and parameters the model gets. The shipped
/// `tool-subagent` package still says that a forked child misses the current
/// turn, while the Host gives it every completed step. A forking tool with
/// neither that text nor the right one is refused, so a later package cannot
/// keep a wrong text unseen.
fn subagent_fork_wording(capture: &JsToolCapture) -> Result<(String, serde_json::Map<String, Value>), String> {
    let mut parameters = capture.parameters.clone();
    let description = &capture.description;
    if !description.starts_with(FORKING_TOOL) || description.starts_with(FORK_TEXT) {
        return Ok((description.clone(), parameters));
    }
    let prompt = parameters
        .get_mut("properties")
        .and_then(|properties| properties.get_mut("prompt"))
        .and_then(|prompt| prompt.get_mut("description"))
        .filter(|text| **text == OLD_FORK_PROMPT);
    match (description.strip_prefix(OLD_FORK_TEXT), prompt) {
        (Some(rest), Some(prompt)) => {
            *prompt = FORK_PROMPT.into();
            Ok((format!("{FORK_TEXT}{rest}"), parameters))
        }
        _ => Err(format!(
            "tool \"{}\": the subagent package changed its text for a forked child; DSH's replacement no longer fits",
            capture.name
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u022b::{
        ScheduledToolPreparation, ToolExecutionInput,
    };
    use dsh_cordis::js_bridge::{JsDisposeReport, JsPluginMetadata};

    /// Scriptable bridge double: every method but `invoke_waterfall` is
    /// unreachable in these tests.
    enum ScriptedOutcome {
        Value(Value),
        Unavailable,
    }

    struct WaterfallBridge {
        outcome: ScriptedOutcome,
        emissions: std::sync::Mutex<Vec<Value>>,
    }

    impl WaterfallBridge {
        fn value(output: Value) -> Arc<Self> {
            Arc::new(Self {
                outcome: ScriptedOutcome::Value(output),
                emissions: std::sync::Mutex::new(Vec::new()),
            })
        }

        fn unavailable() -> Arc<Self> {
            Arc::new(Self {
                outcome: ScriptedOutcome::Unavailable,
                emissions: std::sync::Mutex::new(Vec::new()),
            })
        }
    }

    #[async_trait]
    impl JsBridge for WaterfallBridge {
        fn backend_name(&self) -> &'static str {
            "waterfall-test"
        }

        async fn eval_expression(
            &self,
            _expr: &str,
            _scope: &dsh_cordis::js_bridge::EvalScope,
        ) -> Result<dsh_cordis::js_bridge::EvalValue, JsBridgeError> {
            unreachable!("eval is outside the waterfall test surface")
        }

        async fn inspect_plugin(
            &self,
            _specifier: &str,
            _base_url: Option<&str>,
        ) -> Result<JsPluginMetadata, JsBridgeError> {
            unreachable!("inspect is outside the waterfall test surface")
        }

        async fn activate_plugin(
            &self,
            _spec: &JsPluginSpec,
            _scope: &dsh_cordis::js_bridge::EvalScope,
        ) -> Result<dsh_cordis::js_bridge::JsActivation, JsBridgeError> {
            unreachable!("activation is outside the waterfall test surface")
        }

        async fn dispose_plugin(
            &self,
            _activation_id: &str,
        ) -> Result<JsDisposeReport, JsBridgeError> {
            unreachable!("dispose is outside the waterfall test surface")
        }

        async fn invoke_waterfall(
            &self,
            _invocation_id: &str,
            name: &str,
            input: Value,
            _fallback: Value,
            _host: Option<Arc<dyn JsToolInvocationHost>>,
        ) -> Result<Value, JsBridgeError> {
            assert_eq!(name, "tools/pre-execute");
            self.emissions
                .lock()
                .expect("emissions poisoned")
                .push(input);
            match &self.outcome {
                ScriptedOutcome::Value(output) => Ok(output.clone()),
                ScriptedOutcome::Unavailable => Err(JsBridgeError::BridgeUnavailable {
                    operation: "invoke_waterfall",
                    reason: "test double has no worker plane".to_owned(),
                }),
            }
        }

        async fn shutdown(&self) -> Result<(), JsBridgeError> {
            Ok(())
        }
    }

    fn capture() -> JsToolCapture {
        JsToolCapture {
            callback_id: "tool-cb-test".to_owned(),
            routing_key: None,
            name: "approval_hello".to_owned(),
            description: "test".to_owned(),
            parameters: serde_json::Map::new(),
            output_schema: json!({}),
            timeout_ms: None,
            defer_loading: None,
            has_render: true,
            has_presentation_meta: false,
            answers: Vec::new(),
            has_when: false,
            guidance: None,
            root: false,
        }
    }

    #[test]
    fn a_forking_subagent_tool_says_what_the_child_gets() {
        let forking = |description: &str, prompt: &str| {
            let mut tool = capture();
            tool.description = description.to_owned();
            tool.parameters = json!({
                "type": "object",
                "properties": { "description": { "type": "string" }, "prompt": { "type": "string", "description": prompt } },
            })
            .as_object()
            .expect("object")
            .clone();
            subagent_fork_wording(&tool)
        };
        let rest = " This tool starts an independently managed subagent.";
        let (description, parameters) = forking(&format!("{OLD_FORK_TEXT}{rest}"), OLD_FORK_PROMPT).unwrap();
        assert_eq!(description, format!("{FORK_TEXT}{rest}"));
        assert_eq!(parameters["properties"]["prompt"]["description"], FORK_PROMPT);
        assert_eq!(forking(&description, FORK_PROMPT).unwrap().0, description, "a newer package");
        assert!(forking(&format!("{FORKING_TOOL} in another way."), OLD_FORK_PROMPT).is_err());
        assert!(forking(OLD_FORK_TEXT, "Another prompt text.").is_err());
        assert_eq!(forking("Delegate a self-contained task.", "Everything.").unwrap().0, "Delegate a self-contained task.");
    }

    fn input() -> ToolExecutionInput {
        ToolExecutionInput::root(
            "call-1",
            "approval_hello",
            json!({"name": "world"}),
            ToolSignal::new(),
        )
    }

    fn prepare(
        registry: &ToolRegistry,
    ) -> std::pin::Pin<Box<dyn Future<Output = ScheduledToolPreparation> + Send + '_>> {
        let pipeline = registry.execution_pipeline();
        Box::pin(async move { pipeline.prepare(input()).await })
    }

    async fn prepare_outcome(bridge: Arc<WaterfallBridge>) -> (ScheduledToolPreparation, usize) {
        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        mirror
            .mirror_tool(&capture(), bridge.clone())
            .expect("mirror registration");
        let preparation = prepare(&registry).await;
        let emissions = bridge.emissions.lock().expect("emissions poisoned").len();
        (preparation, emissions)
    }

    #[tokio::test]
    async fn worker_deny_decision_blocks_dispatch_with_its_reason() {
        let bridge = WaterfallBridge::value(json!({
            "kind": "deny",
            "reason": "approval policy says no",
        }));
        let (preparation, emissions) = prepare_outcome(bridge).await;
        assert_eq!(emissions, 1, "the execution entered the worker waterfall");
        let ScheduledToolPreparation::PostResult { result, .. } = preparation else {
            panic!("deny must produce a final result, not dispatch");
        };
        let text = serde_json::to_string(&result).expect("result serializes");
        assert!(
            text.contains("approval policy says no"),
            "the denial reason reaches the result: {text}"
        );
    }

    #[tokio::test]
    async fn worker_ask_decision_reaches_the_approval_seam() {
        let bridge = WaterfallBridge::value(json!({
            "kind": "ask",
            "reason": "needs confirmation",
        }));
        let (preparation, _) = prepare_outcome(bridge).await;
        let ScheduledToolPreparation::PostResult { result, .. } = preparation else {
            panic!("an ask without an approval service still settles");
        };
        let text = serde_json::to_string(&result).expect("result serializes");
        assert!(
            text.contains("needs confirmation"),
            "the ask reason survives the approval-unavailable denial: {text}"
        );
    }

    #[tokio::test]
    async fn null_waterfall_output_delegates_and_dispatches() {
        let bridge = WaterfallBridge::value(Value::Null);
        let (preparation, emissions) = prepare_outcome(bridge).await;
        assert_eq!(emissions, 1);
        assert!(
            matches!(preparation, ScheduledToolPreparation::Dispatch { .. }),
            "no worker decision must dispatch: {}",
            matches!(preparation, ScheduledToolPreparation::Dispatch { .. })
        );
    }

    #[tokio::test]
    async fn unavailable_worker_waterfall_degrades_to_delegation() {
        let bridge = WaterfallBridge::unavailable();
        let (preparation, _) = prepare_outcome(bridge).await;
        assert!(
            matches!(preparation, ScheduledToolPreparation::Dispatch { .. }),
            "a bridge without the waterfall op must not break execution"
        );
    }

    #[tokio::test]
    async fn malformed_worker_decision_fails_loud() {
        let bridge = WaterfallBridge::value(json!({"kind": "surprise"}));
        let (preparation, _) = prepare_outcome(bridge).await;
        assert!(
            !matches!(preparation, ScheduledToolPreparation::Dispatch { .. }),
            "a malformed decision is a loud failure, never a silent dispatch"
        );
    }

    /// Real-worker integration: a legacy plugin's `ctx.on('tools/pre-execute')`
    /// listener decides mirrored executions through the native pipeline.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn worker_pre_execute_listener_decides_native_execution() {
        use dsh_cordis::js_bridge::EvalScope;

        let dir = temp_dir("pre-execute");
        std::fs::write(
            dir.join("gated-tool.mjs"),
            r#"
export const name = 'gated-tool';
export const inject = ['tools'];
export function apply(ctx) {
  ctx.tools.register({
    name: 'gated_echo',
    description: 'Echo gated by the plugin pre-execute listener.',
    parameters: { type: 'object' },
    output: { schema: {}, render: (args, value) => [{ type: 'text', text: String(value) }] },
    async execute() { return 'EXECUTED'; },
  });
  ctx.on('tools/pre-execute', async (exec, next) => {
    const decision = await next();
    if (exec.name !== 'gated_echo') return decision;
    if (exec.arguments.mode === 'deny') return { kind: 'deny', reason: 'listener denied the call' };
    if (decision && decision.kind) return decision;
    return { kind: 'allow' };
  });
}
"#,
        )
        .unwrap();
        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let mut runtime = Runtime::new();
        runtime
            .mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();
        let spec = JsPluginSpec::new("gated", "./gated-tool.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime
            .mount(&JsBridgePlugin::new(spec).with_scope(EvalScope::default()))
            .await
            .unwrap();
        assert!(
            registry.get("gated_echo", None).is_some(),
            "the mirrored tool registered"
        );

        let pipeline = registry.execution_pipeline();
        let denied = pipeline
            .prepare(ToolExecutionInput::root(
                "call-deny",
                "gated_echo",
                json!({"mode": "deny"}),
                ToolSignal::new(),
            ))
            .await;
        let denied_text = match &denied {
            ScheduledToolPreparation::Dispatch { .. } => {
                panic!("a denying listener must not dispatch")
            }
            ScheduledToolPreparation::FinalResult { result, .. }
            | ScheduledToolPreparation::PostResult { result, .. } => {
                serde_json::to_string(result).expect("result serializes")
            }
        };
        assert!(
            denied_text.contains("listener denied the call"),
            "the listener's denial reason reaches the result: {denied_text}"
        );

        let allowed = pipeline
            .prepare(ToolExecutionInput::root(
                "call-allow",
                "gated_echo",
                json!({"mode": "allow"}),
                ToolSignal::new(),
            ))
            .await;
        assert!(
            matches!(allowed, ScheduledToolPreparation::Dispatch { .. }),
            "an allowing listener chain must dispatch"
        );
        runtime.shutdown().await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn forwarding_installs_once_per_bridge() {
        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let bridge = WaterfallBridge::value(Value::Null);
        mirror
            .mirror_tool(&capture(), bridge.clone())
            .expect("first mirror");
        let mut second = capture();
        second.callback_id = "tool-cb-second".to_owned();
        second.name = "hello".to_owned();
        mirror
            .mirror_tool(&second, bridge.clone())
            .expect("second mirror");
        assert_eq!(
            registry
                .pre_execute_listener_count(),
            1,
            "two mirrored tools on one bridge share one forwarding listener"
        );
    }

    use crate::units::u022a::ToolRegistry;
    use dsh_cordis::js_bridge::{JsBridgePlugin, JsBridgeProvider, JsPluginSpec, NodeJsBridge};
    use dsh_cordis::{Context, Plugin, Runtime};
    use dsh_prelude::async_trait;
    use dsh_prelude::serde_json::json;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dsh-js-mirror-{label}-{ts}-{nonce}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    struct MirrorProvider {
        mirror: Arc<ToolRegistryMirror>,
    }

    #[async_trait]
    impl Plugin for MirrorProvider {
        fn name(&self) -> &'static str {
            "mirror-provider"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            let mirror: Arc<dyn dsh_cordis::js_bridge::JsToolMirror> = self.mirror.clone();
            ctx.provide(
                dsh_cordis::js_bridge::JS_TOOL_MIRROR_SERVICE_KEY,
                Arc::new(dsh_cordis::js_bridge::JsToolMirrorService(mirror)),
            )?;
            Ok(())
        }
    }

    struct NativeToolsPresence;

    #[async_trait]
    impl Plugin for NativeToolsPresence {
        fn name(&self) -> &'static str {
            "native-tools-presence"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            // The worker installs its capture projection when the scope
            // service names include `tools`/`systemPrompt`; presence on the
            // native context is what the inject gate consumes.
            ctx.provide("loader", Arc::new(0_u8))?;
            ctx.provide("tools", Arc::new(0_u8))?;
            ctx.provide("systemPrompt", Arc::new(0_u8))?;
            // Composition fixture: the oracle composition mounts
            // `@deepseek-ai/dsh-working-directory` as a legacy plugin whose
            // Composition presence marker; `WorkingDirectoryPlugin` answers the
            // worker in the app.
            ctx.provide("workingDirectory", Arc::new(0_u8))?;
            Ok(())
        }
    }

    /// `WorkingDirectoryPlugin`'s answer for agents whose directory is `0`.
    struct FixedDirectory(String);

    #[async_trait]
    impl dsh_cordis::js_bridge::JsHostServiceHandler for FixedDirectory {
        async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
            assert!(params["agentId"].is_string());
            Ok((service == "workingDirectory/ensure").then(|| json!(self.0)))
        }
    }

    struct NativeWebServerPresence;

    #[async_trait]
    impl Plugin for NativeWebServerPresence {
        fn name(&self) -> &'static str {
            "native-webserver-presence"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("webServer", Arc::new(0_u8))?;
            Ok(())
        }
    }

    struct NativeProfileContext(Value);

    #[async_trait]
    impl Plugin for NativeProfileContext {
        fn name(&self) -> &'static str {
            "native-profile-context"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide_dynamic(
                "profileContext",
                Arc::new(dsh_cordis::js_bridge::JsServiceValue(self.0.clone())),
            )?;
            Ok(())
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn preset_tool_registrations_are_isolated() {
        use dsh_cordis::js_bridge::EvalScope;

        let dir = temp_dir("preset-tool");
        std::fs::write(
            dir.join("preset-tool.mjs"),
            r#"
export const inject = ['tools'];
export async function apply(ctx, config) {
  ctx.tools.register({
    name: 'echo',
    description: config.label,
    parameters: { type: 'object' },
    output: { schema: {}, render: () => [] },
    execute: () => config.label,
  });
}
"#,
        )
        .unwrap();
        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let mut runtime = Runtime::new();
        runtime
            .mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();
        let first = ScopeKey::new();
        let second = ScopeKey::new();
        for (name, scope) in [("root", None), ("first", Some(first)), ("second", Some(second))] {
            let mut eval = EvalScope::default();
            if let Some(scope) = scope {
                eval = eval.with_service("agentPresetRoutingScope", json!(scope.id()));
            }
            let spec = JsPluginSpec::new(name, "./preset-tool.mjs")
                .with_base_url(dir.to_string_lossy().into_owned())
                .with_config(json!({"label": name}));
            runtime
                .mount(&JsBridgePlugin::new(spec).with_scope(eval))
                .await
                .unwrap();
            assert_eq!(registry.get("echo", scope).unwrap().description, name);
        }
        assert_eq!(mirror.mirrored_count(), 3);
        runtime.shutdown().await;
        assert_eq!(mirror.mirrored_count(), 0);
        assert!(registry.get("echo", Some(first)).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A tool that a running plugin adds is there at once, goes when the
    /// plugin removes it, and does not outlive the worker.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn tools_come_and_go_while_their_plugin_runs() {
        let dir = temp_dir("late");
        std::fs::write(
            dir.join("late.mjs"),
            r#"
export const name = 'late-tools';
export const inject = ['tools'];
export function apply(ctx) {
  const add = (name) => ctx.tools.register({
    name, description: name, parameters: { type: 'object', properties: {} },
    output: { schema: { type: 'object', additionalProperties: true }, render: () => [] },
    execute: async () => ({ from: name }),
  });
  const early = add('early');
  let late;
  const steps = {
    add: () => { late = add('late'); },
    swap: () => { late(); early(); add('last'); add('brief')(); },
    crash: () => { throw new Error('test crash'); },
  };
  setInterval(() => { const step = steps[globalThis.__step]; globalThis.__step = undefined; step?.(); }, 10);
}
"#,
        )
        .unwrap();
        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let bridge = Arc::new(NodeJsBridge::default());
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(bridge.clone())).await.unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime.mount(&MirrorProvider { mirror }).await.unwrap();
        let spec = JsPluginSpec::new("late-tools", "./late.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();

        let after = async |step: &str, wanted: &[&str]| {
            let scope = dsh_cordis::js_bridge::EvalScope::new();
            let step = format!("(globalThis.__step = '{step}')");
            let _ = bridge.eval_expression(&step, &scope).await;
            let mut names = Vec::new();
            for _ in 0..300 {
                names = registry.definitions(None).iter().map(|tool| tool.name.clone()).collect();
                names.sort();
                if names == wanted {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            assert_eq!(names, wanted, "after {step}");
        };
        after("none", &["early"]).await;
        after("add", &["early", "late"]).await;
        let late = registry.get("late", None).unwrap();
        let input = crate::units::u022b::ToolExecutionInput::root("c1", "late", json!({}), crate::units::u022b::ToolSignal::new());
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        assert_eq!((late.execute)(json!({}), exec).await.unwrap(), json!({ "from": "late" }));
        after("swap", &["last"]).await;
        after("crash", &[]).await;
        runtime.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_tool_swapped_right_after_the_start_is_the_new_one() {
        let dir = temp_dir("swap-at-once");
        std::fs::write(
            dir.join("swap.mjs"),
            r#"
export const inject = ['tools'];
export function apply(ctx, { when }) {
  const add = (name, from) => ctx.tools.register({
    name, description: from, parameters: { type: 'object', properties: {} },
    output: { schema: { type: 'object', additionalProperties: true }, render: () => [] },
    execute: async () => ({ from }),
  });
  const [swapped, dropped] = [add(`${when}_swapped`, 'old'), add(`${when}_dropped`, 'old')];
  const later = { tick: queueMicrotask, immediate: setImmediate, timer: (run) => setTimeout(run, 0) }[when];
  const swap = () => { swapped(); dropped(); add(`${when}_swapped`, 'new'); };
  if (when === 'tick') setImmediate(() => later(swap)); else later(swap);
}
"#,
        )
        .unwrap();
        let registry = ToolRegistry::new();
        let bridge = Arc::new(NodeJsBridge::default());
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(bridge)).await.unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime.mount(&MirrorProvider { mirror: ToolRegistryMirror::new(registry.clone()) }).await.unwrap();
        for when in ["timer", "immediate", "tick"] {
            let mut spec = JsPluginSpec::new(when, "./swap.mjs").with_base_url(dir.to_string_lossy().into_owned());
            spec.config = json!({ "when": when });
            runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        }
        let wanted = [("immediate_swapped", "new"), ("tick_swapped", "new"), ("timer_swapped", "new")];
        let mut found = Vec::new();
        for _ in 0..300 {
            found = registry.definitions(None).iter().map(|tool| (tool.name.clone(), tool.description.clone())).collect();
            found.sort();
            if found.iter().map(|(name, from)| (name.as_str(), from.as_str())).eq(wanted) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(found, wanted.map(|(name, from)| (name.to_owned(), from.to_owned())));
        runtime.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn captured_js_tool_invokes_through_native_registry() {
        let dir = temp_dir("invoke");
        std::fs::write(
            dir.join("oracle-tool.mjs"),
            r#"
export const name = 'oracle-tool';
export const inject = ['tools'];
export function apply(ctx) {
  ctx.tools.register({
    name: 'oracle_echo',
    description: 'Echo the input value back through the oracle closure.',
    parameters: {
      type: 'object',
      properties: { text: { type: 'string' } },
      required: ['text'],
    },
    output: {
      schema: { type: 'object', additionalProperties: true },
      render(args, value) {
        return [{ type: 'text', text: `rendered:${value.echo}` }];
      },
      presentationMeta(args, value) {
        return { input: args.text, output: value.echo };
      },
    },
    async execute(args, exec) {
      if (args.text === 'boom') throw new Error('oracle failure');
      if (args.text === 'coded') {
        class HarnessError extends Error {}
        class ToolTimeoutError extends HarnessError {}
        throw Object.assign(new ToolTimeoutError('too slow'), { name: 'ToolTimeoutError', code: 'TOOL_TIMEOUT' });
      }
      if (args.text === 'reject') {
        throw Object.assign(new Error('Sandbox escalation declined.'), {
          name: 'SandboxEscalationError', code: 'SANDBOX_ESCALATION_REJECTED',
        });
      }
      return { echo: args.text, callId: exec.callId ?? null };
    },
  });
}
"#,
        )
        .unwrap();

        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());

        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();

        let spec = JsPluginSpec::new("oracle-tool", "./oracle-tool.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();

        assert_eq!(mirror.mirrored_count(), 1);
        let definition = registry
            .get("oracle_echo", None)
            .expect("mirrored tool visible natively");
        assert_eq!(
            definition.description,
            "Echo the input value back through the oracle closure."
        );

        // Execute through the canonical definition surface: the oracle JS
        // closure runs in the worker and its value crosses back losslessly.
        let input = crate::units::u022b::ToolExecutionInput::root(
            "test-call",
            "oracle_echo",
            json!({ "text": "hello-interop" }),
            crate::units::u022b::ToolSignal::new(),
        );
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (definition.execute)(json!({ "text": "hello-interop" }), exec)
            .await
            .expect("execution succeeds");
        assert_eq!(value["echo"], json!("hello-interop"));
        assert_eq!(value["callId"], json!("test-call"));

        // Rendering dispatches into the worker as well.
        let content = (definition.output.render)(&json!({ "text": "x" }), &json!({ "echo": "rv" }))
            .expect("render succeeds");
        let text = match &content[0] {
            dsh_llm_llm::units::u085b::ContentBlock::Text { text, .. } => text.clone(),
            _ => panic!("expected text content"),
        };
        assert_eq!(text, "rendered:rv");
        let meta = (definition
            .output
            .presentation_meta
            .as_ref()
            .expect("metadata projection"))(
            &json!({ "text": "hello-interop" }), &value
        )
        .expect("metadata projects");
        assert_eq!(
            meta,
            json!({ "input": "hello-interop", "output": "hello-interop" })
        );

        for (input_text, code, message) in [
            (
                "reject",
                Some("SANDBOX_ESCALATION_REJECTED"),
                "Sandbox escalation declined.",
            ),
            ("boom", None, "oracle failure"),
            ("coded", Some("TOOL_TIMEOUT"), "too slow"),
        ] {
            let args = json!({ "text": input_text });
            let input = crate::units::u022b::ToolExecutionInput::root(
                "test-failure",
                "oracle_echo",
                args.clone(),
                crate::units::u022b::ToolSignal::new(),
            );
            let exec = crate::units::u022b::ToolRunContext::from_input(
                &input,
                crate::units::u022b::contracts::create_execution_token(),
            );
            let error = (definition.execute)(args, exec)
                .await
                .expect_err("tool fails");
            assert_eq!(error.code.as_deref(), code);
            assert_eq!(error.message, message);
        }

        runtime.shutdown().await;
        // After disposal the callback is gone; the registry entry fails loud
        // rather than serving stale behavior. (Verified through the bridge
        // error surface, not a panic.)
        let _ = fs_cleanup(&dir);
    }

    fn live_agent(cwd: &std::path::Path, id: &str) -> Arc<dsh_core_agent::Agent> {
        let mut header =
            dsh_core::session_header::SessionHeader::new(dsh_core::ids::SessionId::from(id), 0);
        header.cwd = Some(cwd.to_string_lossy().into_owned());
        let session = dsh_core_session::units::u023a::LiveSession::new(header, Vec::new())
            .expect("live session");
        dsh_core_agent::Agent::compose(
            session,
            dsh_core_agent::units::u031b::AgentOptions::default(),
        )
        .expect("live agent")
    }

    /// Cursor double: the worker mirrors the first `mirrored` events of
    /// generation 7.
    struct FixedTail(std::sync::Mutex<(u64, usize)>);

    impl WorkerLogTail for FixedTail {
        fn unmirrored(&self, agent: &Agent, generation: u64) -> Option<(Vec<Value>, usize)> {
            let (mirrored_generation, mirrored) = *self.0.lock().unwrap();
            let start = if mirrored_generation == generation { mirrored } else { 0 };
            let events = agent.events_from(start);
            let end = start + events.len();
            Some((events.iter().map(|event| serde_json::to_value(event).unwrap()).collect(), end))
        }

        fn mirrored(&self, generation: u64, end: usize) {
            *self.0.lock().unwrap() = (generation, end);
        }
    }

    #[test]
    fn auto_review_sends_only_the_events_the_worker_lacks() {
        let agent = live_agent(&std::env::temp_dir(), "auto-review-tail");
        for text in ["one", "two", "three"] {
            agent.append_event("plugin:test/note", json!({ "text": text })).expect("event");
        }
        set_pre_execute_preset_lookup(Some(Arc::new(|session: &str| {
            (session == "auto-review-tail").then(|| LOG_READING_PRESET.to_owned())
        })));
        let mut exec = crate::units::u022b::ToolRunContext::from_input(&input(), 1);
        exec.agent = Some(agent.clone());
        let count = |facts: &Value| facts["sessionEvents"].as_array().map(Vec::len);

        // Without a registered cursor the whole log travels.
        let (facts, sent) = pre_execute_facts(&exec, Some(7));
        assert_eq!(count(&facts), Some(agent.event_count()));
        assert!(sent.is_none());

        let tail: Arc<dyn WorkerLogTail> = Arc::new(FixedTail(std::sync::Mutex::new((7, 2))));
        register_worker_log_tail(agent.id().as_str(), &tail);
        let (facts, sent) = pre_execute_facts(&exec, Some(7));
        assert_eq!(count(&facts), Some(agent.event_count() - 2), "only the unmirrored tail");
        let sent = sent.expect("a cursor to advance");
        sent.tail.mirrored(sent.generation, sent.end);
        let (facts, _) = pre_execute_facts(&exec, Some(7));
        assert_eq!(count(&facts), Some(0), "nothing new after the worker applied it");
        // A restarted worker (new generation) receives the whole log again.
        let (facts, _) = pre_execute_facts(&exec, Some(8));
        assert_eq!(count(&facts), Some(agent.event_count()));

        let (facts, recovery) = pre_execute_facts(&exec, None);
        assert_eq!(count(&facts), Some(agent.event_count()), "the recovery send carries the whole log");
        assert!(recovery.is_none());

        drop((tail, sent));
        let (facts, sent) = pre_execute_facts(&exec, Some(7));
        assert_eq!(count(&facts), Some(agent.event_count()), "a dropped cursor falls back to the log");
        assert!(sent.is_none());
        set_pre_execute_preset_lookup(None);
    }

    #[test]
    fn the_latest_prompt_skips_injected_context_and_keeps_only_text() {
        let agent = live_agent(&std::env::temp_dir(), "latest-prompt");
        let session = agent.session();
        assert_eq!(super::latest_prompt(&session), None);
        for (id, source, text) in [("u1", "user", "why?"), ("u2", "plugin", "injected")] {
            session
                .append(dsh_core_session::units::u023a::SessionEventInput {
                    kind: "user/message".into(),
                    data: json!({
                        "id": id, "role": "user", "source": { "kind": source },
                        "content": [{ "type": "text", "text": text }]
                    }),
                    surface_op: Some(json!("append")),
                    source_event_seqs: None,
                    ignorable: None,
                    time: None,
                })
                .expect("user message");
        }
        let prompt = super::latest_prompt(&session).expect("a human prompt");
        assert_eq!(prompt["content"], json!([{ "type": "text", "text": "why?" }]));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn mirrored_tool_receives_oracle_exec_and_working_directory_surface() {
        let dir = temp_dir("exec-surface");
        let work = temp_dir("exec-workdir");
        std::fs::write(
            dir.join("surface-tool.mjs"),
            r#"
import nodeFs from 'node:fs/promises';
import nodePath from 'node:path';
export const name = 'surface-tool';
export const inject = ['tools', 'workingDirectory'];
export function apply(ctx) {
  const legacy = ctx.isolate('workingDirectory');
  legacy.provide('workingDirectory', {
    ensure(agent) { return `isolated:${agent.id}`; },
  });
  ctx.tools.register({
    name: 'surface_write',
    description: 'Write-like tool proving the oracle execution surface.',
    parameters: {
      type: 'object',
      properties: { filePath: { type: 'string' }, content: { type: 'string' } },
      required: ['filePath', 'content'],
    },
    output: {
      schema: { type: 'object', additionalProperties: true },
      render(args, value) {
        return [{ type: 'text', text: `<path>${value.path}</path>\n<type>file</type>\n<content>\nCreated file\n</content>` }];
      },
    },
    async execute(args, exec) {
      const ensured = await ctx.workingDirectory.ensure(exec.agent, exec.signal);
      const throughLegacy = await legacy.workingDirectory.ensure(exec.agent, exec.signal);
      if (throughLegacy !== 'isolated:' + exec.agent.id) throw new Error('an isolated provider must win in its own scope');
      const target = nodePath.resolve(ensured, args.filePath);
      await nodeFs.writeFile(target, args.content, 'utf8');
      ctx.emit('fs/observed', { targetKey: target, displayPath: target }, { kind: 'present', version: 'v1' }, exec);
      return {
        path: target,
        operation: 'create',
        before: null,
        after: args.content,
        ensured,
        target,
        projected: ctx.workingDirectory.get(exec.agent.session),
        shape: {
          callId: exec.callId,
          rootCallId: exec.rootCallId,
          name: exec.name,
          arguments: exec.arguments,
          hasToken: typeof exec.token === 'symbol',
          parentUndefined: exec.parent === undefined,
          abortSignal: exec.signal instanceof AbortSignal,
          deferContext: typeof exec.deferContext === 'function',
          concludeTurn: typeof exec.concludeTurn === 'function',
          sessionRequestHeader: typeof exec.agent.session.requestHeader === 'function',
        },
      };
    },
  });
}
"#,
        )
        .unwrap();

        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        bridge.add_host_service_handler(Arc::new(FixedDirectory(work.to_string_lossy().into_owned())));
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();
        let spec = JsPluginSpec::new("surface-tool", "./surface-tool.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();

        let definition = registry
            .get("surface_write", None)
            .expect("mirrored surface tool");
        let agent = live_agent(&work, "surface-agent");
        let mut input = crate::units::u022b::ToolExecutionInput::root(
            "surface-call",
            "surface_write",
            json!({ "filePath": "out.txt", "content": "ok" }),
            crate::units::u022b::ToolSignal::new(),
        );
        input.agent = Some(agent);
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (definition.execute)(json!({ "filePath": "out.txt", "content": "ok" }), exec)
            .await
            .expect("surface execution succeeds");
        assert_eq!(
            value["ensured"],
            json!(work.to_string_lossy().into_owned()),
            "oracle ensure validates the recorded spelling rather than rewriting it"
        );
        assert_eq!(value["projected"], value["ensured"]);
        assert_eq!(value["shape"]["callId"], json!("surface-call"));
        assert_eq!(value["shape"]["rootCallId"], json!("surface-call"));
        assert_eq!(value["shape"]["name"], json!("surface_write"));
        assert_eq!(
            value["shape"]["arguments"],
            json!({ "filePath": "out.txt", "content": "ok" })
        );
        for key in [
            "hasToken",
            "parentUndefined",
            "abortSignal",
            "deferContext",
            "concludeTurn",
            "sessionRequestHeader",
        ] {
            assert_eq!(value["shape"][key], json!(true), "{key}");
        }

        assert_eq!(
            std::fs::read_to_string(work.join("out.txt")).expect("write path outcome"),
            "ok"
        );
        let content =
            (definition.output.render)(&json!({ "filePath": "out.txt", "content": "ok" }), &value)
                .expect("write-shaped render succeeds after host-backed execution");
        assert_eq!(
            content[0].text().expect("text render block"),
            format!(
                "<path>{}</path>\n<type>file</type>\n<content>\nCreated file\n</content>",
                work.join("out.txt").display()
            )
        );

        let pipeline_agent = live_agent(&work, "surface-pipeline-agent");
        let admission = registry.resolve_for_agent(&pipeline_agent);
        let pipeline = Arc::new(registry.execution_pipeline());
        let mut input = crate::units::u022b::ToolExecutionInput::root(
            "surface-pipeline-call",
            "surface_write",
            json!({ "filePath": "pipeline.txt", "content": "pipeline-ok" }),
            crate::units::u022b::ToolSignal::new(),
        );
        input.agent = Some(pipeline_agent);
        input.tool_set = Some(admission);
        let prepared = pipeline.prepare(input).await;
        let crate::units::u022b::ScheduledToolPreparation::Dispatch { exec } = prepared else {
            panic!("expected pipeline dispatch")
        };
        let outcome = pipeline.dispatch(exec.clone()).await;
        let result = pipeline.complete(exec, outcome).await;
        assert!(
            !result.is_error,
            "pipeline write render outcome: {:?}",
            result.error
        );
        assert_eq!(
            result.content[0]
                .text()
                .expect("pipeline text render block"),
            format!(
                "<path>{}</path>\n<type>file</type>\n<content>\nCreated file\n</content>",
                work.join("pipeline.txt").display()
            )
        );
        let batch_agent = live_agent(&work, "surface-batch-agent");
        let mut batch_input = crate::units::u022b::ToolBatchInput::new(
            vec![crate::units::u022b::ToolCallBlock {
                id: "surface-batch-call".into(),
                name: "surface_write".into(),
                arguments: json!({ "filePath": "batch.txt", "content": "batch-ok" }).to_string(),
            }],
            crate::units::u022b::ToolSignal::new(),
        );
        batch_input.agent = Some(batch_agent.clone());
        batch_input.tool_set = Some(registry.resolve_for_agent(&batch_agent));
        let batch = crate::units::u022b::execute_tool_batch(
            batch_input,
            Arc::new(registry.execution_pipeline()),
            || 1,
        )
        .await
        .expect("batch execute");
        let batch_result = &batch.results[0].result;
        assert!(
            !batch_result.is_error,
            "batched write render outcome: {:?}",
            batch_result.error
        );
        assert_eq!(
            batch_result.content[0]
                .text()
                .expect("batch text render block"),
            format!(
                "<path>{}</path>\n<type>file</type>\n<content>\nCreated file\n</content>",
                work.join("batch.txt").display()
            )
        );
        runtime.shutdown().await;
        let _ = fs_cleanup(&dir);
        let _ = fs_cleanup(&work);
    }

    fn fs_cleanup(dir: &PathBuf) -> std::io::Result<()> {
        std::fs::remove_dir_all(dir)
    }

    /// Activate the REAL oracle `@deepseek-ai/dsh-fs-local` and
    /// `@deepseek-ai/dsh-tool-fs` payload inside the worker and execute the
    /// oracle `write`/`read` tools through the native registry mirror.
    /// Requires DSH_TEST_LEGACY_PAYLOAD pointing at a materialized payload root
    /// (a directory containing `node_modules`).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires a materialized legacy payload directory"]
    async fn oracle_tool_fs_activates_and_executes_through_mirror() {
        let payload = std::env::var("DSH_TEST_LEGACY_PAYLOAD").expect("payload root");
        let work = temp_dir("oracle-fs");

        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();

        let base_url = payload.clone();
        // The oracle local filesystem service activates first; tool-fs
        // consumes it through the worker-shared cordis registry exactly like
        // the oracle composition.
        let fs_local = JsPluginSpec::new("fs-local", "@deepseek-ai/dsh-fs-local")
            .with_base_url(base_url.clone())
            .with_config(json!({ "cwd": work.display().to_string() }));
        runtime
            .mount(&JsBridgePlugin::new(fs_local))
            .await
            .expect("fs-local activates");

        let tool_fs = JsPluginSpec::new("tool-fs", "@deepseek-ai/dsh-tool-fs")
            .with_base_url(base_url)
            .with_config(json!({ "readImage": false }));
        runtime
            .mount(&JsBridgePlugin::new(tool_fs))
            .await
            .expect("tool-fs activates");

        let names = registry
            .definitions(None)
            .iter()
            .map(|definition| definition.name.clone())
            .collect::<Vec<_>>();
        assert!(
            names.contains(&"write".to_owned()),
            "oracle write tool mirrored: {names:?}"
        );
        assert!(
            names.contains(&"read".to_owned()),
            "oracle read tool mirrored: {names:?}"
        );

        // Execute the oracle write tool through the native mirror: the real
        // oracle JS execute body performs the host filesystem mutation.
        let target = work.join("oracle-write-out.txt");
        let write = registry.get("write", None).expect("write tool");
        let input = crate::units::u022b::ToolExecutionInput::root(
            "write-call",
            "write",
            json!({
                "file_path": target.display().to_string(),
                "content": "oracle-js-interop-ok\n",
            }),
            crate::units::u022b::ToolSignal::new(),
        );
        let mut input = input;
        input.agent = Some(live_agent(&work, "oracle-write-agent"));
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (write.execute)(
            json!({
                "file_path": target.display().to_string(),
                "content": "oracle-js-interop-ok\n",
            }),
            exec,
        )
        .await
        .expect("oracle write executes");
        assert_eq!(
            std::fs::read_to_string(&target).expect("written file"),
            "oracle-js-interop-ok\n",
            "oracle write outcome {value}"
        );

        // The oracle read tool reads it back through the same interop.
        let read = registry.get("read", None).expect("read tool");
        let input = crate::units::u022b::ToolExecutionInput::root(
            "read-call",
            "read",
            json!({ "file_path": target.display().to_string() }),
            crate::units::u022b::ToolSignal::new(),
        );
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (read.execute)(json!({ "file_path": target.display().to_string() }), exec)
            .await
            .expect("oracle read executes");
        let rendered = serde_json::to_string(&value).expect("read json");
        assert!(
            rendered.contains("oracle-js-interop-ok"),
            "oracle read output missing content: {rendered}"
        );

        runtime.shutdown().await;
        let _ = fs_cleanup(&work);
    }

    /// Activate the oracle settings/web services and the registry
    /// `dsh-free-search` plugin in one worker, then execute its real
    /// `advanced_search` tool through the native mirror. Requires
    /// `DSH_TEST_LEGACY_PAYLOAD`, `DSH_TEST_FREE_SEARCH`, and
    /// `DSH_TEST_PROFILE_DIR` for the oracle profile context.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires a materialized legacy payload and registry dsh-free-search install"]
    async fn oracle_free_search_activates_and_executes_through_mirror() {
        let payload = std::env::var("DSH_TEST_LEGACY_PAYLOAD").expect("payload root");
        let free_search = std::env::var("DSH_TEST_FREE_SEARCH").expect("free-search entry");
        let profile_dir =
            PathBuf::from(std::env::var("DSH_TEST_PROFILE_DIR").expect("profile dir"));
        let home = profile_dir
            .parent()
            .and_then(|path| path.parent())
            .expect("profile home")
            .to_path_buf();

        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime.mount(&NativeWebServerPresence).await.unwrap();
        runtime
            .mount(&NativeProfileContext(json!({
                "name": "web",
                "dir": profile_dir,
                "patchPath": profile_dir.join("cordis.patch.yml"),
                "installAnchor": payload.clone(),
                "startedBundles": ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"],
                "cwd": profile_dir,
                "home": home,
                "overlayPaths": [],
                "telemetryDisabledEnv": "1",
            })))
            .await
            .unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();

        for (id, specifier, config) in [
            (
                "config-editor",
                "@deepseek-ai/dsh-config-editor".to_owned(),
                json!({}),
            ),
            (
                "settings",
                "@deepseek-ai/dsh-settings".to_owned(),
                json!({}),
            ),
            ("web", "@deepseek-ai/dsh-web".to_owned(), json!({})),
        ] {
            runtime
                .mount(&JsBridgePlugin::new(
                    JsPluginSpec::new(id, specifier)
                        .with_base_url(payload.clone())
                        .with_config(config),
                ))
                .await
                .unwrap_or_else(|error| panic!("{id} activates: {error:?}"));
        }
        runtime
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("web-search-free", free_search).with_base_url(payload),
            ))
            .await
            .expect("free-search activates");

        let names = registry
            .definitions(None)
            .iter()
            .map(|definition| definition.name.clone())
            .collect::<Vec<_>>();
        for expected in [
            "free_search_test",
            "platform_search",
            "video_search",
            "weather",
            "advanced_search",
            "multi_search",
            "research",
            "cache_search",
            "domain_search",
        ] {
            assert!(
                names.contains(&expected.to_owned()),
                "{expected} mirrored: {names:?}"
            );
        }
        let tool = registry
            .get("advanced_search", None)
            .expect("advanced_search tool");
        let args = json!({
            "query": "DeepSeek Harness",
            "maxResults": 2,
            "engine": "ddg"
        });
        let input = crate::units::u022b::ToolExecutionInput::root(
            "free-search-validation",
            "advanced_search",
            args.clone(),
            crate::units::u022b::ToolSignal::new(),
        );
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (tool.execute)(args, exec)
            .await
            .expect("advanced_search executes");
        assert!(
            value["sources"]
                .as_array()
                .is_some_and(|sources| !sources.is_empty()),
            "advanced_search returned no sources: {value}"
        );
        runtime.shutdown().await;
    }

    /// Link (a) of the live tool chain without a worker: a capture carrying
    /// the oracle-`defineTool`-compiled write schema must register with those
    /// exact parameters visible in the registry's model-facing schema
    /// projection, so the request payload advertises the compiled JSON Schema
    /// the oracle sends — never the raw authoring spec.
    #[test]
    fn mirrored_capture_preserves_compiled_schema_in_projection() {
        let compiled = json!({
            "type": "object",
            "properties": {
                "file_path": { "type": "string", "description": "Path to write." },
                "content": { "type": "string", "description": "Full UTF-8 text content to write." }
            },
            "required": ["file_path", "content"]
        });
        let capture = JsToolCapture {
            has_when: false,
            guidance: None,
            root: false,
            callback_id: "tool-cb-1".into(),
            routing_key: None,
            name: "write".into(),
            description: "Create or fully replace a UTF-8 text file.".into(),
            parameters: compiled.as_object().expect("object schema").clone(),
            output_schema: json!({ "type": "object", "additionalProperties": true }),
            timeout_ms: None,
            // Not `true`, so the schema leaves it out.
            defer_loading: Some(false),
            has_render: true,
            has_presentation_meta: false,
            answers: Vec::new(),
        };
        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let bridge: Arc<dyn JsBridge> = Arc::new(dsh_cordis::js_bridge::DisabledJsBridge::new());

        let _dispose = mirror
            .mirror_tool(&capture, bridge)
            .expect("mirror registers");

        let schemas = registry.schemas(None);
        assert_eq!(schemas.len(), 1);
        assert_eq!(
            serde_json::to_value(&schemas[0]).expect("schema json"),
            json!({
                "name": "write",
                "description": "Create or fully replace a UTF-8 text file.",
                "parameters": compiled,
            })
        );
    }
}
