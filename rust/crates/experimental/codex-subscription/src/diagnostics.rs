//! The report a user can paste into a public issue, in the original's
//! `support-2` format (diagnostic-compact.js, diagnostic-events.js). Never accept
//! payloads, headers, exception strings, paths or account identifiers as evidence.
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

const CAPACITY: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Area {
    Login,
    Model,
    Catalog,
    Quota,
    Reset,
    Search,
    Image,
    Connectors,
}
impl Area {
    fn key(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Model => "model",
            Self::Catalog => "catalog",
            Self::Quota => "quota",
            Self::Reset => "quota-reset",
            Self::Search => "search",
            Self::Image => "image",
            Self::Connectors => "connectors",
        }
    }
}
/// What cloud compaction did since the app started.
#[derive(Default, Clone, Copy)]
pub(crate) struct Compactions {
    pub requests: u64,
    pub received: u64,
    pub saved: u64,
    pub reused: u64,
}
#[derive(Default)]
struct History {
    sequence: u64,
    recent: VecDeque<Value>,
    failed: BTreeMap<Area, Value>,
    /// The newest failed answer.
    stream: Option<u64>,
    actions: VecDeque<Value>,
    dropped_actions: u64,
    compactions: Compactions,
}
#[derive(Default, Clone)]
pub(crate) struct Evidence(Arc<Mutex<History>>);
pub(crate) struct Attempt {
    evidence: Evidence,
    area: Area,
    start: Instant,
    status: &'static str,
    facts: Map<String, Value>,
}
/// A fixed code of this app, never a sentence.
fn token(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
fn public_model(id: &str) -> bool {
    id.strip_prefix("gpt-").is_some_and(|rest| {
        (1..=64).contains(&rest.len())
            && rest.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-'))
    })
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}
impl Attempt {
    pub fn finish(mut self, ok: bool) {
        self.status = if ok { "ok" } else { "failed" };
    }
    pub fn cancel(mut self) {
        self.status = "cancelled";
    }
    /// `reason` is the failure's own code; the answer's HTTP status goes along.
    pub fn fail(mut self, reason: &str, status: Option<f64>) {
        self.status = "failed";
        if token(reason) {
            self.facts.insert("reason".into(), json!(reason));
        }
        let status = status.filter(|s| (100. ..600.).contains(s)).map(|s| s as u16);
        let code = match reason {
            _ if status.is_some() => Some("http-error"),
            "TIMEOUT" | "Timeout" | "catalogTimeout" => Some("timeout"),
            "TRANSPORT" | "STREAM_CLOSED" | "Service" | "WEB_FETCH_NETWORK_ERROR" => Some("network"),
            _ => None,
        };
        if let Some(code) = code {
            self.facts.insert("code".into(), json!(code));
        }
        if let Some(status) = status {
            self.facts.insert("httpStatus".into(), json!(status));
        }
    }
    pub fn model(&mut self, id: &str, route: &'static str, transport: &'static str) {
        if public_model(id) {
            self.facts.insert("model".into(), json!(id));
        }
        self.facts.insert("route".into(), json!(route));
        self.facts.insert("requestedTransport".into(), json!(transport));
    }
    /// Whether part of the answer had arrived.
    pub fn delivered(&mut self) {
        self.facts.entry("contentDelivered").or_insert(json!(true));
    }
}
impl Drop for Attempt {
    fn drop(&mut self) {
        let mut h = self.evidence.history();
        h.sequence += 1;
        let elapsed = match self.start.elapsed().as_secs() {
            0 => "under-1s",
            1..=4 => "1-5s",
            5..=14 => "5-15s",
            _ => "over-15s",
        };
        let mut event = json!({"at":now(),"sequence":h.sequence,"area":self.area.key(),"status":self.status,"elapsed":elapsed});
        if let Some(event) = event.as_object_mut() {
            event.append(&mut self.facts);
        }
        if self.status == "failed" {
            h.failed.insert(self.area, event.clone());
            if self.area == Area::Model {
                h.stream = Some(h.sequence);
            }
        }
        if h.recent.len() >= CAPACITY {
            h.recent.pop_front();
        }
        h.recent.push_back(event);
    }
}
/// What the user did, by the original's operation names (diagnostic-operations.js).
fn action(method: &str) -> bool {
    matches!(
        method,
        "login/start"
            | "login/submit"
            | "login/cancel"
            | "logout"
            | "account/select"
            | "account/remove"
            | "preferences/update"
            | "usage"
            | "preferences/models"
            | "storage/status"
            | "storage/clear-forecast"
    )
}
/// Every event of `keep`, and the newest and the last failed one of each kind.
fn digest(events: Vec<Value>, kind: impl Fn(&Value) -> String, keep: impl Fn(&Value) -> bool) -> Vec<Value> {
    let mut shown = std::collections::BTreeSet::new();
    let (mut latest, mut failed) = (BTreeMap::new(), BTreeMap::new());
    for (at, event) in events.iter().enumerate() {
        if keep(event) {
            shown.insert(at);
        }
        latest.insert(kind(event), at);
        if event["status"] == "failed" {
            failed.insert(kind(event), at);
        }
    }
    shown.extend(latest.into_values().chain(failed.into_values()));
    let picked = |(at, event): (usize, Value)| shown.contains(&at).then_some(event);
    events.into_iter().enumerate().filter_map(picked).collect()
}
/// The bundle's version; a program outside a bundle has none.
fn app_version() -> Option<String> {
    let plist = std::env::current_exe().ok()?.parent()?.with_file_name("Info.plist");
    let text = std::fs::read_to_string(plist).ok()?;
    let rest = text.split_once("CFBundleShortVersionString")?.1.split_once("<string>")?.1;
    let version = rest.split_once('<')?.0;
    let valid = version.len() <= 64
        && version.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'));
    valid.then(|| version.to_owned())
}

/// What the report adds to the recorded events.
pub(crate) struct Facts {
    /// `Err` when the account store did not answer in time.
    pub signed_in: Result<bool, &'static str>,
    pub catalog: Option<Value>,
    pub login: Option<String>,
    pub websocket: Value,
}
impl Evidence {
    fn history(&self) -> MutexGuard<'_, History> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    pub fn start(&self, area: Area) -> Attempt {
        Attempt {
            evidence: self.clone(),
            area,
            start: Instant::now(),
            status: "abandoned",
            facts: Map::new(),
        }
    }
    pub fn compaction(&self, count: impl FnOnce(&mut Compactions)) {
        count(&mut self.history().compactions);
    }
    /// Note the outcome of a call, without what it asked or returned.
    pub fn acted(&self, method: &str, code: Option<&str>) {
        if !action(method) {
            return;
        }
        let mut h = self.history();
        if h.actions.len() >= CAPACITY {
            h.actions.pop_front();
            h.dropped_actions += 1;
        }
        let status = if code.is_some() { "failed" } else { "completed" };
        let mut event = json!({"at":now(),"action":method,"source":"rpc","status":status});
        if let Some(code) = code.filter(|code| token(code)) {
            event["code"] = json!(code);
        }
        h.actions.push_back(event);
    }
    pub fn report(&self, facts: Facts, prefs: &Value) -> Value {
        let h = self.history();
        let oldest = h.recent.front().and_then(|v| v["sequence"].as_u64()).unwrap_or(0);
        let mut events: Vec<_> = h
            .failed
            .values()
            .filter(|v| v["sequence"].as_u64().is_some_and(|s| s < oldest))
            .chain(&h.recent)
            .cloned()
            .collect();
        events.sort_by_key(|v| v["sequence"].as_u64());
        let retained = events.len();
        let dropped = h.sequence - retained as u64;
        let kind = |event: &Value| format!("{}:{}", event["area"], event["model"]);
        let mut network = digest(events, kind, |event| event["area"] == "model");
        let (mut attempt, mut last) = (0, None);
        for event in &mut network {
            let sequence = event.as_object_mut().and_then(|event| event.remove("sequence"));
            if event["area"] == "model" {
                attempt += 1;
                event["attempt"] = json!(format!("op{attempt}"));
                if sequence.as_ref().and_then(Value::as_u64) == h.stream && h.stream.is_some() {
                    last = Some(event["attempt"].clone());
                }
            }
        }
        let mut config = crate::preferences::status(prefs, None);
        if ["auto", "codex", "dsh"].iter().any(|source| prefs["searchProvider"] == *source) {
            config["searchProvider"] = prefs["searchProvider"].clone();
        }
        let mut safe = Map::new();
        for key in [
            "accountFailover",
            "connectionMode",
            "compactionMode",
            "contextMode",
            "searchProvider",
            "speedMode",
            "outputVerbosity",
            "autoQuotaRetry",
            "quickQuotaMode",
            "reasoningCache",
            "retryPolicy",
            "reviewModel",
        ] {
            if !config[key].is_null() {
                safe.insert(key.into(), config[key].clone());
            }
        }
        let mut report = json!({
            "format":"support-2",
            "plugin":"3.3.0",
            "runtime":{"platform":std::env::consts::OS,"arch":std::env::consts::ARCH,"native":true},
            "generatedAt":now(),
            "account":match facts.signed_in {Ok(true)=>"signed-in",Ok(false)=>"signed-out",Err(_)=>"unknown"},
            "configuration":safe,
        });
        if let Some(version) = app_version() {
            report["dsh"] = json!(version);
        }
        if let Some(catalog) = facts.catalog {
            report["catalog"] = catalog;
        }
        if let Some(phase) = facts.login.filter(|phase| token(phase)) {
            report["login"] = json!({"phase":phase});
        }
        if let Err(reason) = facts.signed_in {
            report["unavailable"] = json!([{"id":"account","reason":reason}]);
        }
        if dropped > 0 || h.dropped_actions > 0 {
            report["historyTruncated"] = json!(true);
        }
        report["networkHistory"] = json!({"scope":"plugin-process","capacity":CAPACITY,"dropped":dropped,"retained":retained,"exported":network.len()});
        report["network"] = json!(network);
        report["websocket"] = facts.websocket;
        report["websocket"]["scope"] = json!("plugin-process");
        if let Some(last) = last {
            report["lastModelStreamFailure"] = json!({"attempt":last});
        }
        let kind = |event: &Value| event["action"].to_string();
        report["operations"] = json!(digest(h.actions.iter().cloned().collect(), kind, |_| false));
        let c = h.compactions;
        report["pluginCompaction"] = json!({"requests":c.requests,"checkpointsReceived":c.received,"checkpointsSaved":c.saved,"checkpointsReused":c.reused});
        report
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn facts() -> Facts {
        Facts {
            signed_in: Ok(true),
            catalog: Some(json!({"source":"online","refresh":"ok"})),
            login: None,
            websocket: json!({"requests":0}),
        }
    }
    // tests/diagnostic-compact.test.mjs
    #[test]
    fn the_last_failure_is_kept_without_private_configuration() {
        let e = Evidence::default();
        let mut attempt = e.start(Area::Model);
        attempt.model("gpt-6-sol", "host", "websocket");
        attempt.delivered();
        attempt.fail("SERVER", Some(503.));
        for _ in 0..40 {
            e.start(Area::Quota).finish(true);
        }
        e.start(Area::Catalog).fail("private fixture text", None);
        let prefs = json!({"customInstructions":"private-fixture","speedMode":"private-fixture","searchProvider":"codex","accountId":"private-fixture"});
        let report = e.report(facts(), &prefs);
        assert!(!report.to_string().contains("private"));
        assert_eq!(report["format"], "support-2");
        assert_eq!(report["configuration"]["searchProvider"], "codex");
        assert_eq!(report["account"], "signed-in");
        let rows: Vec<_> = report["network"].as_array().unwrap().iter().map(|v| (v["area"].as_str().unwrap(), v["status"].as_str().unwrap())).collect();
        assert_eq!(rows, [("model", "failed"), ("quota", "ok"), ("catalog", "failed")]);
        let model = &report["network"][0];
        assert_eq!((&model["model"], &model["httpStatus"], &model["code"]), (&json!("gpt-6-sol"), &json!(503), &json!("http-error")));
        assert_eq!(report["lastModelStreamFailure"]["attempt"], "op1");
        assert_eq!(report["networkHistory"], json!({"scope":"plugin-process","capacity":32,"dropped":9,"retained":33,"exported":3}));
        assert_eq!(report["historyTruncated"], true);
    }
    #[test]
    fn every_answer_is_listed_and_actions_once() {
        let e = Evidence::default();
        for id in ["gpt-6-sol", "gpt-6-sol", "my private model"] {
            let mut attempt = e.start(Area::Model);
            attempt.model(id, "host", "sse");
            attempt.finish(true);
        }
        e.start(Area::Model).cancel();
        drop(e.start(Area::Model));
        for code in [Some("accountRenewSignIn"), None, None] {
            e.acted("account/select", code);
        }
        e.acted("usage/history", None);
        let report = e.report(Facts { signed_in: Err("inspection-timeout"), ..facts() }, &Value::Null);
        assert!(!report.to_string().contains("private"));
        let network = report["network"].as_array().unwrap();
        assert_eq!(network.iter().map(|v| v["attempt"].as_str().unwrap()).collect::<Vec<_>>(), ["op1", "op2", "op3", "op4", "op5"]);
        assert_eq!(network[4]["status"], "abandoned");
        assert!(report.get("lastModelStreamFailure").is_none() && report.get("historyTruncated").is_none());
        assert_eq!(report["operations"].as_array().unwrap().len(), 2);
        assert_eq!(report["operations"][0]["code"], "accountRenewSignIn");
        assert_eq!(report["unavailable"], json!([{"id":"account","reason":"inspection-timeout"}]));
    }
}
