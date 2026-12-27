//! Plugin `tools/execute` and `tools/post-execute` listeners and tool guards.
//!
//! All of them cover every tool, native ones included, and cost nothing while
//! no plugin listens. The worker runs the listener chain; the Host keeps the
//! tool body and the validation of what the chain returns.

use std::sync::Arc;

use dsh_cordis::js_bridge::{JsBridge, JsToolInvocationHost};
use dsh_prelude::{
    async_trait,
    serde_json::{self, Value, json},
    tokio::{
        self,
        sync::{mpsc, oneshot},
    },
    uuid,
};

use super::js_mirror::{call_facts, invocation_error};
use crate::units::u022b::{
    BoxFuture, ContentBlock, ExecuteOutput, HarnessError, Next, PostExecuteInput,
    PluginToolGuards, PostExecuteOutput, PostToolDecision, TOOL_ABORTED, ToolErrorInfo,
    ToolExecutionResult, ToolGuardDenial, ToolRunContext, ToolSignal, UserMessage, WaterfallListener, contracts::BodyRun, fuse_tool_signals,
};

pub(super) fn hook_facts(exec: &ToolRunContext) -> Value {
    exec.share();
    let mut facts = call_facts(exec);
    if let (Some(agent), Some(map)) = (exec.agent.as_ref(), facts.as_object_mut()) {
        map.insert("agentId".into(), agent.id().as_str().into());
        map.insert("requestHeader".into(), agent.request_header().into());
    }
    facts
}

fn malformed(event: &str, detail: impl std::fmt::Display) -> HarnessError {
    HarnessError::named(
        "HarnessError",
        format!("a plugin returned an invalid {event} result: {detail}"),
        "JS_TOOL_HOOK_FAILED",
    )
}

/// Run one hook in the worker, cancelling it when the call is aborted.
async fn run_hook(
    bridge: &Arc<dyn JsBridge>,
    name: &str,
    signal: &ToolSignal,
    input: Value,
    fallback: Value,
    host: Option<Arc<dyn JsToolInvocationHost>>,
) -> Result<Value, HarnessError> {
    let id = uuid::Uuid::new_v4().to_string();
    let call = bridge.invoke_waterfall(&id, name, input, fallback, host);
    tokio::pin!(call);
    let outcome = tokio::select! {
        outcome = &mut call => outcome,
        _ = signal.wait() => {
            // The abort is sent without waiting for its acknowledgement, and
            // the aborted hook gets a bounded time to return: a plugin that
            // keeps waiting must not hold a stopped Turn open.
            let abort = {
                let bridge = bridge.clone();
                let id = id.clone();
                async move { let _ = bridge.abort_invocation(&id, None).await; }
            };
            tokio::spawn(abort);
            match tokio::time::timeout(ABORTED_HOOK_GRACE, &mut call).await {
                Ok(outcome) => outcome,
                Err(_) => {
                    eprintln!(
                        "[tools] plugin hook {name} did not return within {} ms of the call's abort",
                        ABORTED_HOOK_GRACE.as_millis()
                    );
                    return Err(HarnessError::abort(
                        format!("{name} did not return after the call was aborted"),
                        TOOL_ABORTED,
                    ));
                }
            }
        }
    };
    outcome.map_err(invocation_error)
}

/// How long an aborted plugin hook may take to return.
const ABORTED_HOOK_GRACE: std::time::Duration = std::time::Duration::from_millis(1500);

/// A wrapper's request for the tool body, and where its result goes.
type Dispatch = (BodyRun, oneshot::Sender<Result<Value, String>>);

fn reply_with(reply: oneshot::Sender<Result<Value, String>>, result: &ExecuteOutput) {
    let _ = reply.send(match result {
        Ok(result) => serde_json::to_value(result).map_err(|error| error.to_string()),
        Err(error) => Err(error.message.clone()),
    });
}

/// Lets a `tools/execute` wrapper run, and cancel, the tool body.
struct ExecuteHost {
    dispatch: mpsc::Sender<Dispatch>,
    cancel: ToolSignal,
}

#[async_trait]
impl JsToolInvocationHost for ExecuteHost {
    async fn invoke_service(
        &self,
        service: &str,
        method: &str,
        args: Value,
    ) -> Result<Value, String> {
        match (service, method) {
            ("tools", "dispatch") => {
                let (reply, result) = oneshot::channel();
                let closed = || "the tool call is already settled".to_owned();
                let body = BodyRun {
                    arguments: args.get("arguments").cloned(),
                    own_signal: args["ownSignal"] == true,
                };
                self.dispatch.send((body, reply)).await.map_err(|_| closed())?;
                result.await.map_err(|_| closed())?
            }
            ("tools", "abort") => {
                let message = args["message"].as_str().unwrap_or("tool call aborted");
                self.cancel.abort(HarnessError::abort(message, TOOL_ABORTED));
                Ok(Value::Null)
            }
            _ => Err(format!("{service}.{method} is not available to tools/execute listeners")),
        }
    }
}

/// `tools/execute`: plugins wrap the dispatch of every tool.
pub(super) struct JsExecuteListener(pub(super) Arc<dyn JsBridge>);

impl WaterfallListener<ToolRunContext, ExecuteOutput> for JsExecuteListener {
    fn call<'a>(
        &'a self,
        exec: &'a ToolRunContext,
        next: Next<'a, ExecuteOutput>,
    ) -> BoxFuture<'a, ExecuteOutput> {
        Box::pin(async move {
            if !self.0.listens_to("tools/execute") {
                return next.run().await;
            }
            let outer = exec.signal();
            let cancel = ToolSignal::new();
            let (dispatch, mut requests) = mpsc::channel::<Dispatch>(1);
            let hook = run_hook(
                &self.0,
                "tools/execute",
                &outer,
                hook_facts(exec),
                Value::Null,
                Some(Arc::new(ExecuteHost { dispatch, cancel: cancel.clone() })),
            );
            tokio::pin!(hook);
            let mut next = Some(next);
            let mut produced: Option<ToolExecutionResult> = None;
            let outcome = loop {
                tokio::select! {
                    outcome = &mut hook => break outcome?,
                    Some((run, reply)) = requests.recv() => {
                        let Some(next) = next.take() else {
                            let _ = reply.send(Err("next() called multiple times".into()));
                            continue;
                        };
                        let caller = if run.own_signal { ToolSignal::new() } else { outer.clone() };
                        let mut signal = fuse_tool_signals(&caller, &cancel);
                        exec.replace_signal(signal.signal.clone());
                        exec.set_body(run);
                        let result = match next.run_owned() {
                            Err(body) => body.await,
                            Ok(mut body) => {
                                let answered = loop {
                                    tokio::select! {
                                        biased;
                                        result = &mut body => break Ok(result),
                                        outcome = &mut hook => break Err(outcome),
                                        Some((_, reply)) = requests.recv() => {
                                            let _ = reply.send(Err("next() called multiple times".into()));
                                        }
                                    }
                                };
                                match answered {
                                    Ok(result) => result,
                                    // An aborted call ends once its body has.
                                    Err(outcome) if outer.aborted() => {
                                        cancel.abort(HarnessError::abort("tool call aborted", TOOL_ABORTED));
                                        let _ = body.await;
                                        signal.dispose();
                                        exec.replace_signal(outer.clone());
                                        break outcome?;
                                    }
                                    // The wrapper's answer is the call's. It may
                                    // still wait for what the body gives.
                                    Err(outcome) => {
                                        tokio::spawn(async move {
                                            reply_with(reply, &body.await);
                                            signal.dispose();
                                        });
                                        break outcome?;
                                    }
                                }
                            }
                        };
                        signal.dispose();
                        exec.replace_signal(outer.clone());
                        reply_with(reply, &result);
                        produced = Some(result?);
                    }
                }
            };
            if outcome["unchanged"] == true {
                return produced.ok_or_else(|| malformed("tools/execute", "no result"));
            }
            serde_json::from_value(outcome["result"].clone())
                .map_err(|error| malformed("tools/execute", error))
        })
    }
}

/// `ctx.tools.guard()`: what a plugin's guards refuse, whoever allowed it.
pub(super) struct JsToolGuards(pub(super) Arc<dyn JsBridge>);

impl PluginToolGuards for JsToolGuards {
    fn check<'a>(
        &'a self,
        exec: &'a ToolRunContext,
    ) -> BoxFuture<'a, Result<Option<ToolGuardDenial>, HarnessError>> {
        Box::pin(async move {
            // A guard whose plugin process ended comes back with the next one.
            if !self.0.listens_to(GUARD) && !self.0.lost_listener(GUARD) {
                return Ok(None);
            }
            let denial = run_hook(&self.0, GUARD, &exec.signal(), hook_facts(exec), Value::Null, None).await?;
            if denial.is_null() {
                return Ok(None);
            }
            Ok(Some(ToolGuardDenial {
                reason: denial["reason"].as_str().ok_or_else(|| malformed(GUARD, "no reason"))?.to_owned(),
                info: match denial.get("info") {
                    None | Some(Value::Null) => None,
                    Some(info) => Some(
                        serde_json::from_value(info.clone()).map_err(|error| malformed(GUARD, error))?,
                    ),
                },
            }))
        })
    }
}

/// Not an event: the worker reports it while a plugin has a guard.
const GUARD: &str = "tools/guard";

/// `tools/post-execute`: plugins accept, replace or block a finished result.
pub(super) struct JsPostExecuteListener(pub(super) Arc<dyn JsBridge>);

impl WaterfallListener<PostExecuteInput, PostExecuteOutput> for JsPostExecuteListener {
    fn call<'a>(
        &'a self,
        input: &'a PostExecuteInput,
        next: Next<'a, PostExecuteOutput>,
    ) -> BoxFuture<'a, PostExecuteOutput> {
        Box::pin(async move {
            if !self.0.listens_to("tools/post-execute") {
                return next.run().await;
            }
            let fallback = next.run().await?;
            let mut facts = hook_facts(&input.exec);
            facts["result"] = serde_json::to_value(&input.result)
                .map_err(|error| malformed("tools/post-execute", error))?;
            let decision = run_hook(
                &self.0,
                "tools/post-execute",
                &input.exec.signal(),
                facts,
                decision_to_wire(&fallback),
                None,
            )
            .await?;
            decision_from_wire(decision)
        })
    }
}

/// `tools/ptc-dispatch-log`: plugins may replace the logged copy of one tool
/// result inside a program. `dispatch` holds the facts beside the outer call.
pub async fn shape_dispatch_log(
    bridge: &Arc<dyn JsBridge>,
    exec: &ToolRunContext,
    dispatch: Value,
) -> Result<Vec<ContentBlock>, HarnessError> {
    let mut facts = hook_facts(exec);
    facts["dispatch"] = dispatch;
    let content = run_hook(bridge, DISPATCH_LOG, &exec.signal(), facts, Value::Null, None).await?;
    serde_json::from_value(content).map_err(|error| malformed(DISPATCH_LOG, error))
}

/// The event [`shape_dispatch_log`] serves.
pub const DISPATCH_LOG: &str = "tools/ptc-dispatch-log";

fn decision_to_wire(decision: &PostToolDecision) -> Value {
    let (mut wire, contexts) = match decision {
        PostToolDecision::Accept { content, value, additional_contexts } => {
            let mut wire = json!({ "kind": "accept" });
            if let Some(content) = content {
                wire["content"] = json!(content);
            }
            if let Some(value) = value {
                wire["value"] = value.clone();
            }
            (wire, additional_contexts)
        }
        PostToolDecision::Block { feedback, info, additional_contexts } => {
            let mut wire = json!({ "kind": "block", "feedback": feedback });
            if let Some(info) = info {
                wire["info"] = json!(info);
            }
            (wire, additional_contexts)
        }
    };
    if !contexts.is_empty() {
        wire["additionalContexts"] = json!(contexts);
    }
    wire
}

fn decision_from_wire(mut wire: Value) -> PostExecuteOutput {
    let invalid = |error| malformed("tools/post-execute", error);
    let field = |wire: &mut Value, name: &str| wire.get_mut(name).map(Value::take);
    let additional_contexts: Vec<UserMessage> = field(&mut wire, "additionalContexts")
        .map(serde_json::from_value)
        .transpose()
        .map_err(invalid)?
        .unwrap_or_default();
    let blocks = |value: Option<Value>| -> Result<Option<Vec<ContentBlock>>, HarnessError> {
        value.map(serde_json::from_value).transpose().map_err(invalid)
    };
    match wire["kind"].as_str() {
        Some("accept") => Ok(PostToolDecision::Accept {
            content: blocks(field(&mut wire, "content"))?,
            value: field(&mut wire, "value"),
            additional_contexts,
        }),
        Some("block") => Ok(PostToolDecision::Block {
            feedback: blocks(field(&mut wire, "feedback"))?
                .ok_or_else(|| malformed("tools/post-execute", "a block decision needs feedback"))?,
            info: field(&mut wire, "info")
                .map(serde_json::from_value::<ToolErrorInfo>)
                .transpose()
                .map_err(invalid)?,
            additional_contexts,
        }),
        kind => Err(malformed("tools/post-execute", format!("unknown decision {kind:?}"))),
    }
}
