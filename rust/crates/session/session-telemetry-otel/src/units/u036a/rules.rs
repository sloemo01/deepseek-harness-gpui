//! The plugins' `session-telemetry/record` rules.
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use dsh_cordis::Context;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsBridge, JsCompatFacade};
use dsh_prelude::serde_json::{Value, from_value, json};

use super::types::SessionTelemetryRecord;

/// The event's name in the original.
const EVENT: &str = "session-telemetry/record";
/// Records asked about at once.
const BATCH: usize = 64;
/// The original has no limit: its listeners run inside the capture itself.
const LIMIT: Duration = Duration::from_secs(30);

/// Rules a record must pass before it is queued for upload.
#[async_trait::async_trait]
pub trait RecordRules: Send + Sync {
    /// Whether there is a rule now, or was one that got lost.
    fn any(&self) -> bool;
    /// One answer for each record, in order; an error keeps its record back.
    async fn apply(&self, records: Vec<SessionTelemetryRecord>) -> Vec<Result<SessionTelemetryRecord, String>>;
}

struct PluginRules<F> {
    bridge: F,
    limit: Duration,
}

pub(super) fn from_plugins(ctx: &Context) -> Arc<dyn RecordRules> {
    let services = ctx.weak_services();
    let bridge = move || {
        services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY).map(|facade| facade.bridge().clone())
    };
    Arc::new(PluginRules { bridge, limit: LIMIT })
}

#[async_trait::async_trait]
impl<F: Fn() -> Option<Arc<dyn JsBridge>> + Send + Sync> RecordRules for PluginRules<F> {
    fn any(&self) -> bool {
        (self.bridge)().is_some_and(|bridge| bridge.listens_to(EVENT) || bridge.lost_listener(EVENT))
    }

    async fn apply(&self, records: Vec<SessionTelemetryRecord>) -> Vec<Result<SessionTelemetryRecord, String>> {
        let mut answers = Vec::with_capacity(records.len());
        for batch in records.chunks(BATCH) {
            match self.ask(batch).await {
                Ok(batch) => answers.extend(batch),
                Err(error) => {
                    answers.extend(batch.iter().map(|_| Err(format!("the plugins could not be asked: {error}"))));
                }
            }
        }
        answers
    }
}

impl<F: Fn() -> Option<Arc<dyn JsBridge>> + Send + Sync> PluginRules<F> {
    async fn ask(&self, batch: &[SessionTelemetryRecord]) -> Result<Vec<Result<SessionTelemetryRecord, String>>, String> {
        static CALLS: AtomicU64 = AtomicU64::new(0);
        let bridge = (self.bridge)().ok_or("the plugin worker is gone")?;
        if bridge.lost_listener(EVENT) {
            return Err("the plugin with the rule is gone".to_owned());
        }
        let id = format!("{EVENT}:{}", CALLS.fetch_add(1, Ordering::Relaxed));
        let call = bridge.invoke_waterfall(&id, EVENT, json!({ "records": batch }), Value::Null, None);
        let answer = dsh_prelude::tokio::time::timeout(self.limit, call)
            .await
            .map_err(|_| "no answer in time".to_owned())?
            .map_err(|error| error.to_string())?;
        let answers = answer["answers"].as_array().ok_or("the plugin with the rule is gone")?;
        if answers.len() != batch.len() {
            return Err("an answer is missing".to_owned());
        }
        Ok(answers.iter().map(read_answer).collect())
    }
}

fn read_answer(answer: &Value) -> Result<SessionTelemetryRecord, String> {
    if let Some(error) = answer["failed"].as_str() {
        return Err(error.to_owned());
    }
    if answer["record"]["sourceEvent"].is_null() {
        return Err("Session log record withheld: redaction removed sourceEvent".to_owned());
    }
    from_value(answer["record"].clone()).map_err(|error| format!("a rule returned no record: {error}"))
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
