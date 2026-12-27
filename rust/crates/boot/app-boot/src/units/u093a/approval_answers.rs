//! Plugins that answer approval requests, once the person allowed them to.
//!
//! The original's listeners share one `approval/request` chain with the
//! person's card: those registered with `prepend` are asked before it and the
//! others after it. Two answerers stand at those places here. Each runs the
//! allowed plugins' listeners in the worker and is the rest of the chain to
//! them. Whatever is not a decision leaves the request to that rest, so the
//! card is there when a plugin fails or takes too long.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use dsh_cordis::js_bridge::{JsBridge, JsToolInvocationHost, NodeJsBridge};
use dsh_cordis::Runtime;
pub use dsh_host_plugin_inventory::approval_answerers;
use dsh_interaction_user_approval::units::u009c::{
    AnswererResponse, AnswererResult, ApprovalAnswererNext, ApprovalOutcome, ApprovalRequest,
    ApprovalService, answerer_fn,
};
use dsh_prelude::async_trait;
use dsh_prelude::futures::FutureExt as _;
use dsh_prelude::futures::future::{BoxFuture, Shared};
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::{anyhow, tokio, tracing};
use dsh_vendor_loader::units::u101b::{LIVE_LOADER_SERVICE_KEY, LiveLoader};
use tokio::sync::watch;

use crate::units::u093d::resolver::bare_package_name;

/// The event's name in the original.
const EVENT: &str = "approval/request";

/// How long the plugins may think before the request passes them by. Time the
/// person takes over the card does not count.
const PATIENCE: Duration = Duration::from_secs(60);

/// DSH's own control of the Mac is never a plugin's to approve.
const COMPUTER_USE_TOOLS: &str = "cua_driver_native__";

/// Rows of the plugins allowed to answer, with their package names.
type AllowedRows = Arc<dyn Fn() -> HashMap<String, String> + Send + Sync>;

/// Ask the plugins the person allowed, around the card of `runtime`'s
/// approval service.
pub fn install_approval_answers(bridge: &Arc<NodeJsBridge>, runtime: &Runtime) {
    let (Some(approval), Some(loader)) = (
        runtime.get::<ApprovalService>("approval"),
        runtime.get::<LiveLoader>(LIVE_LOADER_SERVICE_KEY),
    ) else {
        return;
    };
    let loader: Weak<LiveLoader> = Arc::downgrade(&loader);
    install(bridge, &approval, PATIENCE, Arc::new(move || allowed_rows(&loader)));
}

fn allowed_rows(loader: &Weak<LiveLoader>) -> HashMap<String, String> {
    let allowed = approval_answerers::current().map(|answerers| answerers.allowed()).unwrap_or_default();
    let Some(loader) = loader.upgrade().filter(|_| !allowed.is_empty()) else {
        return HashMap::new();
    };
    loader
        .rows()
        .activations()
        .into_iter()
        .filter_map(|row| Some((row.id, bare_package_name(&row.name)?)))
        .filter(|(_, package)| allowed.contains(package))
        .collect()
}

fn install(bridge: &Arc<NodeJsBridge>, approval: &Arc<ApprovalService>, patience: Duration, rows: AllowedRows) {
    for before_person in [true, false] {
        let (bridge, rows) = (bridge.clone(), rows.clone());
        // The answerers live as long as the service.
        let _keep = approval.answerers().register(None, before_person, answerer_fn(move |request, next| {
            let (bridge, rows) = (bridge.clone(), rows.clone());
            async move { ask(&bridge, &rows, before_person, patience, request, next).await }
        }));
    }
}

async fn ask(
    bridge: &NodeJsBridge,
    rows: &AllowedRows,
    before_person: bool,
    patience: Duration,
    request: ApprovalRequest,
    next: ApprovalAnswererNext,
) -> AnswererResult {
    if !bridge.listens_to(EVENT) || request.tool_name().starts_with(COMPUTER_USE_TOOLS) {
        return next().await;
    }
    let rows = rows();
    let Some(agent) = request.agent().identity().filter(|_| !rows.is_empty()) else {
        return next().await;
    };
    let mut input = json!({
        "agentId": agent,
        "rows": rows.keys().collect::<Vec<_>>(),
        "beforePerson": before_person,
        "toolName": request.tool_name(),
    });
    for (key, value) in [
        ("callId", request.call_id().map(|id| json!(id))),
        ("reason", request.reason().map(|reason| json!(reason))),
        ("displayReason", request.display_reason().map(|reason| json!(reason))),
    ] {
        if let Some(value) = value {
            input[key] = value;
        }
    }
    let rest = Arc::new(Rest { next, answer: Mutex::default(), asked: watch::Sender::new(false) });
    static ASKED: AtomicU64 = AtomicU64::new(0);
    let invocation = format!("approval-{}", ASKED.fetch_add(1, Ordering::Relaxed));
    let withdrawn = async {
        match request.signal() {
            Some(signal) => signal.wait().await,
            None => std::future::pending().await,
        }
    };
    let reply = tokio::select! {
        reply = bridge.invoke_waterfall(&invocation, EVENT, input, Value::Null, Some(rest.clone())) => match reply {
            Ok(reply) => reply,
            Err(error) => {
                tracing::warn!("the plugins did not answer an approval request: {error}");
                Value::Null
            }
        },
        why = async {
            tokio::select! {
                () = withdrawn => "the request was withdrawn",
                () = rest.too_long(patience) => "no answer in time",
            }
        } => {
            tracing::warn!("a plugin still held an approval request: {why}");
            let _ = bridge.abort_invocation(&invocation, Some(why.to_owned())).await;
            Value::Null
        }
    };
    let decision = reply["outcome"].as_str().and_then(decision);
    match (decision, reply["row"].as_str().and_then(|row| rows.get(row))) {
        (Some(outcome), Some(package)) => {
            request.answered_by(package);
            Ok(AnswererResponse::Outcome(outcome))
        }
        _ => rest.answer().await,
    }
}

/// What a listener may decide. `unavailable` is the absence of an answer.
fn decision(outcome: &str) -> Option<ApprovalOutcome> {
    [ApprovalOutcome::AllowedOnce, ApprovalOutcome::Rejected, ApprovalOutcome::Cancelled]
        .into_iter()
        .find(|known| known.as_str() == outcome)
}

/// The chain after the plugins, run at most once.
struct Rest {
    next: ApprovalAnswererNext,
    answer: Mutex<Option<Shared<BoxFuture<'static, Result<AnswererResponse, String>>>>>,
    /// Whether it is being asked right now.
    asked: watch::Sender<bool>,
}

impl Rest {
    async fn answer(&self) -> AnswererResult {
        let answer = self
            .answer
            .lock()
            .expect("approval rest poisoned")
            .get_or_insert_with(|| {
                let next = (self.next)();
                async move { next.await.map_err(|error| error.to_string()) }.boxed().shared()
            })
            .clone();
        self.asked.send_replace(true);
        let answer = answer.await;
        self.asked.send_replace(false);
        answer.map_err(anyhow::Error::msg)
    }

    /// Returns once the plugins kept the request for `patience` at a stretch.
    async fn too_long(&self, patience: Duration) {
        let mut asked = self.asked.subscribe();
        loop {
            let _ = asked.wait_for(|asked| !asked).await;
            if tokio::time::timeout(patience, asked.wait_for(|asked| *asked)).await.is_err() {
                return;
            }
        }
    }
}

#[async_trait]
impl JsToolInvocationHost for Rest {
    async fn invoke_service(&self, service: &str, method: &str, _args: Value) -> Result<Value, String> {
        if (service, method) != ("approval", "next") {
            return Err(format!("an approval listener cannot call {service}.{method}"));
        }
        match self.answer().await {
            Ok(AnswererResponse::Outcome(outcome)) => Ok(json!(outcome.as_str())),
            Ok(AnswererResponse::Invalid) => Ok(json!(ApprovalOutcome::Unavailable.as_str())),
            Err(error) => Err(error.to_string()),
        }
    }
}

#[cfg(test)]
#[path = "approval_answers_tests.rs"]
mod tests;
