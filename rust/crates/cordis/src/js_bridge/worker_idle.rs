//! State for stopping the plugin worker while the app is idle and replaying
//! it on the next demand (`NodeJsBridge::suspend_if_idle`).
//!
//! The host never learns that the worker restarted: the bridge keeps every
//! live activation in a journal, replays it into the fresh worker in the
//! same order with the same parameters, and translates the callback ids the
//! host kept to the ids the new worker handed out. Host registrations the
//! worker made through service calls (per-agent tools, authorization flows,
//! the Auto preset) are kept across the stop; the replay's identical
//! re-registrations are answered by the bridge instead of the host.

use crate::js_bridge::{JsActivation, JsGuardVerdict};
use crate::js_bridge::remote_endpoints::RemoteEndpoints;
use dsh_prelude::serde_json::{self, Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

dsh_prelude::tokio::task_local! {
    /// Set while the host answers one worker service call. Calls made from
    /// inside it are part of the worker's own work and pass the restart gate,
    /// which would otherwise wait for the activation that made the call.
    pub(super) static IN_WORKER_SERVICE_CALL: bool;
    pub(super) static IN_EXCLUSIVE_CALL: bool;
}

/// Request and response bodies the Inspector plugin keeps for its Network
/// panel unless the row sets `maxJournalBytes`. Its own default, 256 MiB, fills
/// with everything plugins download, whether or not its panel is ever opened.
const INSPECTOR_JOURNAL_BYTES: u64 = 16 * 1024 * 1024;

/// Whether `specifier`, a package name or the path it resolved to, is the
/// Inspector plugin.
fn is_inspector(specifier: &str) -> bool {
    const PACKAGE: &str = "@deepseek-ai/dsh-experimental-inspector";
    specifier == PACKAGE || specifier.contains(&format!("/{PACKAGE}/"))
}

/// Whether the running Host call came from inside a plugin's
/// `hmr.runExclusive`, which already holds the reload lock.
pub fn in_exclusive_call() -> bool {
    IN_EXCLUSIVE_CALL.try_with(|value| *value).unwrap_or(false)
}

/// Make `work`, which a service call starts on a task of its own, count as
/// part of that call: its own worker calls then pass during a replay, which
/// may be waiting for them.
pub fn within_worker_service_call<F: std::future::Future>(work: F) -> impl std::future::Future<Output = F::Output> {
    IN_WORKER_SERVICE_CALL.scope(in_worker_service_call(), work)
}

pub(super) fn in_worker_service_call() -> bool {
    IN_WORKER_SERVICE_CALL.try_with(|value| *value).unwrap_or(false)
}

/// Worker lifecycle as the restart gate sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum WorkerPhase {
    /// Calls run against the current worker, spawning one if none exists.
    #[default]
    Running,
    /// An idle stop is checking pins or shutting the worker down.
    Stopping,
    /// Stopped while idle; the next demand replays the journal.
    Suspended,
    /// One caller is replaying the journal; everyone else waits.
    Rehydrating,
}

/// One live activation, as the host saw it.
#[derive(Debug)]
pub(super) struct JournalEntry<P = Box<str>> {
    pub activation_id: String,
    pub row: String,
    pub specifier: String,
    /// The exact `activate` request parameters as JSON. Parsed, the service
    /// values in them take ten times the memory, in every row.
    pub params: P,
    /// The result returned to the host; its callback ids are host ids.
    pub activation: JsActivation,
}

// Split the serialized request at a bounded number of WireScope boundaries.
// These are sharing hints, not a parser: even nested matches leave every byte
// intact. Compare only with the previous row, never retaining it or an index.
fn request_parts(request: &str, previous: &[Arc<str>]) -> Box<[Arc<str>]> {
    const MIN_SHARED: usize = 512;
    let mut cuts = Vec::new();
    if request.len() >= MIN_SHARED {
        for marker in [
            r#""scope":{"#, r#""env":"#, r#""cwd":"#, r#""isolationRealms":"#,
            r#""serviceNames":"#, r#""services":"#, r#""specifier":"#,
        ] {
            if let Some(offset) = request.find(marker) {
                cuts.push(offset);
            }
        }
        cuts.sort_unstable();
    }
    cuts.push(request.len());
    let mut start = 0;
    let mut parts = Vec::new();
    for (i, &end) in cuts.iter().enumerate() {
        // Isolate a large field even when preceded by a short unique prefix.
        if end - start < MIN_SHARED && cuts.get(i + 1).is_some_and(|next| next - end < MIN_SHARED) {
            continue;
        }
        let part = &request[start..end];
        parts.push(previous.iter().find(|old| old.as_ref() == part)
            .cloned().unwrap_or_else(|| Arc::from(part)));
        start = end;
    }
    parts.into_boxed_slice()
}

type StoredRow = Arc<JournalEntry<Box<[Arc<str>]>>>;

/// A restart snapshots only references; disposal removes the live row even
/// if a snapshot still owns it. No journal data outlives the last snapshot.
#[derive(Debug, Default, Clone)]
pub(super) struct ActivationJournal(Vec<StoredRow>);

impl ActivationJournal {
    pub fn push(&mut self, entry: JournalEntry) {
        let JournalEntry { activation_id, row, specifier, params, mut activation } = entry;
        let previous = self.0.last().map_or(&[][..], |last| last.params.as_ref());
        let params = request_parts(&params, previous);
        // Only the journal's copy is trimmed. map_replayed_activation checks
        // service names, not their potentially large values. All captures,
        // their order and the eligibility guard must survive unchanged.
        for value in activation.provided_services.values_mut() {
            *value = Value::Null;
        }
        activation.logs = Vec::new();
        activation.listener_records = Vec::new();
        activation.declared_inject = Vec::new();
        activation.resolved_name = String::new();
        activation.activation_id = String::new();
        self.0.push(Arc::new(JournalEntry { activation_id, row, specifier, params, activation }));
    }

    /// Replay one activation with another config, at its place.
    pub fn set_config(&mut self, activation_id: &str, config: &Value) {
        let Some(index) = self.0.iter().position(|entry| entry.activation_id == activation_id) else { return };
        let entry = &self.0[index];
        let Ok(mut params) = serde_json::from_str::<Value>(&entry.params.concat()) else { return };
        params["config"] = config.clone();
        let previous = index.checked_sub(1).map_or(&[][..], |before| self.0[before].params.as_ref());
        self.0[index] = Arc::new(JournalEntry {
            activation_id: entry.activation_id.clone(),
            row: entry.row.clone(),
            specifier: entry.specifier.clone(),
            params: request_parts(&params.to_string(), previous),
            activation: entry.activation.clone(),
        });
    }

    pub fn retain(&mut self, keep: impl FnMut(&StoredRow) -> bool) { self.0.retain(keep); }
    pub fn clear(&mut self) { self.0.clear(); }
    pub fn len(&self) -> usize { self.0.len() }
}

/// Only actual replay needs contiguous JSON. Eligibility scans borrow the
/// metadata without joining any strings; the joined buffer dies per row.
pub(super) struct ReplayRow<'a> {
    pub row: &'a str,
    pub specifier: &'a str,
    pub activation: &'a JsActivation,
    pub params: ReplayParams<'a>,
}

pub(super) struct ReplayParams<'a>(&'a [Arc<str>], OnceLock<String>);

impl std::ops::Deref for ReplayParams<'_> {
    type Target = str;

    fn deref(&self) -> &str {
        if let [only] = self.0 {
            return only;
        }
        self.1.get_or_init(|| self.0.concat())
    }
}

impl<'a> IntoIterator for &'a ActivationJournal {
    type Item = ReplayRow<'a>;
    type IntoIter = std::iter::Map<std::slice::Iter<'a, StoredRow>, fn(&'a StoredRow) -> ReplayRow<'a>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|entry| ReplayRow {
            row: &entry.row,
            specifier: &entry.specifier,
            activation: &entry.activation,
            params: ReplayParams(&entry.params, OnceLock::new()),
        })
    }
}

/// Restart gate and replay journal.
#[derive(Debug, Default)]
pub(super) struct IdleState {
    pub phase: WorkerPhase,
    /// Host calls currently using the worker.
    pub leases: usize,
    pub journal: ActivationJournal,
    /// Last `setWebAppUrl` value, re-sent after a replay.
    pub web_app_url: Option<String>,
    /// Config fields edited since boot, by row id. `null` removes a field.
    pub row_config: HashMap<String, serde_json::Map<String, Value>>,
    /// Last `agents/inbox` facts per agent, without the `inserted` message.
    pub inbox: HashMap<String, Value>,
    /// Latest native upload seat, including withdrawal. Journaled scopes
    /// predate a late desktop connection and may describe an expired seat.
    pub file_upload_seat: Option<(u64, bool)>,
    /// Desktop-only import capability. Keep a tombstone so a delayed event
    /// cannot resurrect a withdrawn route on the next worker replay.
    pub import_limits_seat: Option<Value>,
    /// The optional recovery row is published after some consumers boot.
    /// Remember withdrawal too, so stale activation snapshots stay inactive.
    pub session_resume_seat: Option<(u64, bool)>,
    /// Only the provider generation crosses idle replay, never a log or a
    /// predicate. A live exclusion independently pins its worker.
    pub session_log_seat: Option<(u64, bool)>,
    pub last_activity: Option<Instant>,
    /// Set when a replay failed: idle stop stays off for this process.
    pub disabled: Option<String>,
    pub last_restart: Option<Duration>,
    /// Remote methods the plugins offer; true while an idle worker is stopped.
    pub remote_endpoints: RemoteEndpoints,
}

impl IdleState {
    /// The worker ended with its activations. What the host told it (its
    /// address, native seats, pending messages) stays true and is not sent
    /// again, so the next worker starts from it.
    pub fn forget_run(&mut self) {
        self.journal.clear();
        self.remote_endpoints.forget_run();
    }

    /// Give an `activate` request the config its row has now, with DSH's own
    /// defaults for the Inspector's options the row leaves unset.
    pub fn apply_row_config(&self, params: &mut Value) {
        let edits = params.get("id").and_then(Value::as_str).and_then(|id| self.row_config.get(id));
        let inspector = params.get("specifier").and_then(Value::as_str).is_some_and(is_inspector);
        if edits.is_none() && !inspector {
            return;
        }
        let config = &mut params["config"];
        if !config.is_object() {
            *config = json!({});
        }
        let fields = config.as_object_mut().expect("config is an object");
        for (key, value) in edits.into_iter().flatten() {
            if value.is_null() {
                fields.remove(key);
            } else {
                fields.insert(key.clone(), value.clone());
            }
        }
        // The stall profiler interrupts the main thread every 5 ms. macOS starts
        // an `open` it is still deciding on again after each interruption, so
        // opening a file in a protected folder such as Desktop may never end.
        let defaults = [("maxJournalBytes", json!(INSPECTOR_JOURNAL_BYTES)), ("profileStalls", json!(false))];
        for (name, value) in defaults.into_iter().filter(|_| inspector) {
            if fields.get(name).is_none_or(Value::is_null) {
                fields.insert(name.into(), value);
            }
        }
    }

    pub fn record_push(&mut self, name: &str, args: &Value) {
        match name {
            "deepseekChatImport/provided" | "deepseekChatImport/disposed" => {
                let disposed = name == "deepseekChatImport/disposed";
                let Some(text) = args.get("generation").and_then(Value::as_str) else { return };
                let Ok(generation) = text.parse::<u64>() else { return };
                if generation == 0 || text != generation.to_string()
                    || (!disposed && (args["maxUploadBytes"] != 33_554_432
                        || args["maxSessions"] != 1000 || args["account"] != false
                        || args["disposed"] == true))
                {
                    return;
                }
                let previous = self.import_limits_seat.as_ref().and_then(|seat| {
                    Some((seat["generation"].as_str()?.parse::<u64>().ok()?, seat["disposed"] == true))
                });
                if previous.is_none_or(|current| (generation, disposed) > current) {
                    self.import_limits_seat = Some(if disposed {
                        json!({"generation":text,"disposed":true})
                    } else {
                        json!({"generation":text,"maxUploadBytes":args["maxUploadBytes"],
                            "maxSessions":args["maxSessions"],"account":false})
                    });
                }
            }
            "sessionLogDeepSeek/provided" | "sessionLogDeepSeek/disposed" => {
                let disposed = name == "sessionLogDeepSeek/disposed";
                let Some(text) = args.get("generation").and_then(Value::as_str) else { return };
                let Ok(generation) = text.parse::<u64>() else { return };
                let update = (generation, disposed);
                if generation != 0 && text == generation.to_string()
                    && self.session_log_seat.is_none_or(|current| update > current)
                {
                    self.session_log_seat = Some(update);
                }
            }
            "sessionAutoResume/provided" | "sessionAutoResume/disposed" => {
                let disposed = name == "sessionAutoResume/disposed";
                let Some(text) = args.get("generation").and_then(Value::as_str) else { return };
                let Ok(generation) = text.parse::<u64>() else { return };
                if generation == 0 || text != generation.to_string()
                    || (!disposed && args["nativeSessionAutoResume"] != true)
                {
                    return;
                }
                let update = (generation, disposed);
                if self.session_resume_seat.is_none_or(|current| update > current) {
                    self.session_resume_seat = Some(update);
                }
            }
            "fileUploads/provided" | "fileUploads/disposed" => {
                let disposed = name == "fileUploads/disposed";
                let Some(text) = args.get("generation").and_then(Value::as_str) else { return };
                let Ok(generation) = text.parse::<u64>() else { return };
                if generation == 0 || text != generation.to_string()
                    || (!disposed && args.get("agentResolverRegistered") != Some(&Value::Bool(true)))
                {
                    return;
                }
                // Withdrawal wins a tie regardless of delivery order.
                let update = (generation, disposed);
                if self.file_upload_seat.is_none_or(|current| update > current) {
                    self.file_upload_seat = Some(update);
                }
            }
            "agents/inbox" => {
                if let Some(agent) = args.get("agentId").and_then(Value::as_str) {
                    let mut facts = args.clone();
                    if let Some(map) = facts.as_object_mut() {
                        map.remove("inserted");
                    }
                    self.inbox.insert(agent.to_owned(), facts);
                }
            }
            "loader/config" => {
                if let (Some(id), Some(edits)) =
                    (args.get("id").and_then(Value::as_str), args.get("config").and_then(Value::as_object))
                {
                    self.row_config.entry(id.to_owned()).or_default().extend(edits.clone());
                }
            }
            "agents/snapshot" => {
                if let Some(roster) = args.as_array() {
                    let live: HashSet<&str> = roster
                        .iter()
                        .filter_map(|facts| facts.get("id").and_then(Value::as_str))
                        .collect();
                    self.inbox.retain(|agent, _| live.contains(agent.as_str()));
                }
            }
            _ => {}
        }
    }
}

/// Facts about one journaled row offered to the idle-stop eligibility rule.
#[derive(Debug, Clone, Copy)]
pub struct JsIdleRow<'a> {
    pub row: &'a str,
    pub specifier: &'a str,
    pub guard_verdict: Option<&'a JsGuardVerdict>,
}

/// Decides whether one row is rebuildable by replay; `Err` names why not.
pub type JsIdleEligibility = dyn Fn(JsIdleRow<'_>) -> Result<(), String> + Send + Sync;

/// One host registration a worker service call made.
#[derive(Debug, Clone)]
pub(super) struct Registration {
    pub service: String,
    pub host_id: Option<String>,
    pub agent_id: Option<String>,
    /// The host's answer, repeated to a replay that registers the same thing.
    pub reply: Value,
}

#[derive(Debug, Default)]
pub(super) struct ReplayWindow {
    pub seen: HashSet<String>,
    pub forward: HashMap<String, String>,
}

/// Registrations, callback id translation and service-call accounting,
/// shared with the worker reader task.
#[derive(Debug, Default)]
pub(super) struct Ledger {
    pub records: HashMap<String, Registration>,
    /// Host callback id -> current worker callback id.
    pub forward: HashMap<String, String>,
    /// Current worker callback id -> host callback id.
    pub reverse: HashMap<String, String>,
    pub replay: Option<ReplayWindow>,
    /// The worker is running its disposers for an idle stop.
    pub suspending: bool,
    pub in_flight_service_calls: usize,
    pub tool_restrictions: usize,
    /// Subagents a plugin started and has not disposed; the plugin holds
    /// their handles, which a replay cannot give back.
    pub started_subagents: usize,
    /// A post-activation topology registration a replay cannot reproduce.
    pub dynamic_topology: Option<String>,
}

/// Teardown calls an idle stop's disposers make. The host keeps what they
/// would remove, because the replay registers the same things again.
const SUSPEND_TEARDOWN_CALLS: &[&str] = &[
    "agents/unregisterTool",
    "agents/unregisterCommand",
    "registrations/remove",
    "registrations/removePreset",
    "authorization/unregisterFlow",
    "permissionPresets/unregisterAuto",
    "web/disposeRoute",
    "llm/disposeAdapter",
    "subagents/disposeMember",
    "agents/revokeToolsRestriction",
];

/// How the reader answers one worker service call.
#[derive(Debug)]
pub(super) enum ServiceRoute {
    /// Answer through the normal owners with (possibly translated) params.
    Normal,
    /// Answer this value without consulting any owner.
    Reply(Value),
    /// A registration to forward and record under `identity`.
    Register { identity: String, record: Registration },
    /// A removal of the recorded registration `identity`.
    Unregister { identity: Option<String> },
    RestrictTools,
}

/// Identity of a registration: what it registers, without the worker
/// callback id. Equal registrations (two rows adding the same tool) are told
/// apart by an occurrence index in [`Ledger::route`].
fn registration_identity(service: &str, params: &Value) -> Option<(String, Registration)> {
    let mut comparable = params.clone();
    let (kind, host_id, agent_id) = match service {
        "agents/registerTool" | "agents/registerCommand" => {
            let agent = params.get("agentId")?.as_str()?.to_owned();
            let id = params.get("capture")?.get("callbackId")?.as_str()?.to_owned();
            if let Some(capture) = comparable.get_mut("capture").and_then(Value::as_object_mut) {
                capture.remove("callbackId");
            }
            let kind = if service == "agents/registerTool" { "tool" } else { "command" };
            (kind, Some(id), Some(agent))
        }
        "authorization/registerFlow" => {
            let id = params.get("callbackId")?.as_str()?.to_owned();
            if let Some(map) = comparable.as_object_mut() {
                map.remove("callbackId");
            }
            ("flow", Some(id), None)
        }
        "permissionPresets/registerAuto" => ("auto", None, None),
        _ => return None,
    };
    Some((
        format!("{kind}\u{1f}{comparable}"),
        Registration {
            service: service.to_owned(),
            host_id,
            agent_id,
            reply: Value::Null,
        },
    ))
}

/// The worker-side id field of an unregister call.
fn unregister_id_field(service: &str) -> Option<&'static str> {
    match service {
        "agents/unregisterTool" | "agents/unregisterCommand" => Some("registrationId"),
        "authorization/unregisterFlow" | "web/disposeRoute" | "llm/disposeAdapter" | "registrations/remove" => {
            Some("callbackId")
        }
        _ => None,
    }
}

impl Ledger {
    /// Decide how to answer one worker service call; rewrites worker ids in
    /// `params` to the ids the host knows. `replayable` marks a call made by
    /// work the host replays (an activation's apply), so topology it
    /// registers is reproducible and does not pin the worker.
    pub fn route(&mut self, service: &str, params: &mut Value, replayable: bool) -> ServiceRoute {
        if self.suspending && SUSPEND_TEARDOWN_CALLS.contains(&service) {
            return ServiceRoute::Reply(Value::Null);
        }
        if let Some(field) = unregister_id_field(service)
            && let Some(id) = params.get(field).and_then(Value::as_str).map(str::to_owned)
            && let Some(host) = self.reverse.get(&id).cloned()
        {
            params[field] = Value::String(host);
        }
        match service {
            "registrations/addPreset" => {
                self.dynamic_topology.get_or_insert_with(|| "a plugin registered a preset by itself".to_owned());
                ServiceRoute::Normal
            }
            "web/registerRoute" | "web/registerUpgrade" | "web/registerIndexTap" | "llm/replaceAdapter"
            | "registrations/add" | "registrations/remove" | "registrations/removePreset" => {
                if !replayable {
                    self.dynamic_topology.get_or_insert_with(|| {
                        format!("worker registered {service} after activation")
                    });
                }
                ServiceRoute::Normal
            }
            "agents/restrictTools" => ServiceRoute::RestrictTools,
            "agents/revokeToolsRestriction" => {
                self.tool_restrictions = self.tool_restrictions.saturating_sub(1);
                ServiceRoute::Normal
            }
            "subagents/startActivation" => {
                self.started_subagents += 1;
                ServiceRoute::Normal
            }
            "subagents/disposeMember" => {
                self.started_subagents = self.started_subagents.saturating_sub(1);
                ServiceRoute::Normal
            }
            "permissionPresets/unregisterAuto" => ServiceRoute::Unregister {
                identity: self
                    .records
                    .iter()
                    .find(|(_, record)| record.service == "permissionPresets/registerAuto")
                    .map(|(identity, _)| identity.clone()),
            },
            "agents/unregisterTool" | "agents/unregisterCommand" | "authorization/unregisterFlow" => {
                let field = unregister_id_field(service).unwrap_or("callbackId");
                let id = params.get(field).and_then(Value::as_str);
                let identity = self
                    .records
                    .iter()
                    .find(|(_, record)| record.service != "permissionPresets/registerAuto" && record.host_id.as_deref() == id)
                    .map(|(identity, _)| identity.clone());
                ServiceRoute::Unregister { identity }
            }
            _ => {
                let Some((base, record)) = registration_identity(service, params) else {
                    return ServiceRoute::Normal;
                };
                let slot = |index: usize| format!("{base}\u{1f}{index}");
                if let Some(window) = self.replay.as_mut() {
                    // The first recorded equal registration this replay has
                    // not matched yet is the one being registered again.
                    let prefix = slot(0);
                    let prefix = &prefix[..prefix.len() - 1];
                    let matched = self
                        .records
                        .keys()
                        .filter(|identity| {
                            identity.starts_with(prefix) && !window.seen.contains(*identity)
                        })
                        .min_by_key(|identity| identity[prefix.len()..].parse::<usize>().unwrap_or(usize::MAX))
                        .cloned();
                    if let Some(identity) = matched {
                        let existing = &self.records[&identity];
                        if let (Some(host), Some(new)) = (&existing.host_id, &record.host_id) {
                            window.forward.insert(host.clone(), new.clone());
                        }
                        let reply = existing.reply.clone();
                        window.seen.insert(identity);
                        return ServiceRoute::Reply(reply);
                    }
                }
                let identity = (0..)
                    .map(slot)
                    .find(|identity| {
                        !self.records.contains_key(identity)
                            && !self
                                .replay
                                .as_ref()
                                .is_some_and(|window| window.seen.contains(identity))
                    })
                    .expect("an unused registration slot exists");
                if let Some(window) = self.replay.as_mut() {
                    window.seen.insert(identity.clone());
                }
                ServiceRoute::Register { identity, record }
            }
        }
    }

    /// Translate a host callback id to the current worker's id.
    pub fn to_worker(&self, id: &str) -> Option<String> {
        self.forward.get(id).cloned()
    }

    pub fn forget_run(&mut self) {
        self.records.clear();
        self.forward.clear();
        self.reverse.clear();
        self.replay = None;
        self.suspending = false;
        self.tool_restrictions = 0;
        self.started_subagents = 0;
        self.dynamic_topology = None;
    }

    /// End a replay: adopt the translations and return the registrations
    /// the replay did not repeat, which the host must remove.
    pub fn finish_replay(&mut self, mut forward: HashMap<String, String>) -> Vec<Registration> {
        let window = self.replay.take().unwrap_or_default();
        forward.extend(window.forward);
        forward.retain(|host, worker| host != worker);
        self.reverse = forward
            .iter()
            .map(|(host, worker)| (worker.clone(), host.clone()))
            .collect();
        self.forward = forward;
        let stale: Vec<String> = self
            .records
            .keys()
            .filter(|identity| !window.seen.contains(*identity))
            .cloned()
            .collect();
        stale
            .into_iter()
            .filter_map(|identity| self.records.remove(&identity))
            .collect()
    }
}

/// The host call that removes `record`.
pub(super) fn unregister_call(record: &Registration) -> Option<(&'static str, Value)> {
    match record.service.as_str() {
        "agents/registerTool" => Some((
            "agents/unregisterTool",
            json!({ "agentId": record.agent_id, "registrationId": record.host_id }),
        )),
        "agents/registerCommand" => Some((
            "agents/unregisterCommand",
            json!({ "agentId": record.agent_id, "registrationId": record.host_id }),
        )),
        "authorization/registerFlow" => Some((
            "authorization/unregisterFlow",
            json!({ "callbackId": record.host_id }),
        )),
        "permissionPresets/registerAuto" => Some(("permissionPresets/unregisterAuto", json!({}))),
        _ => None,
    }
}

/// Compare a replayed activation with the recorded one and map every
/// recorded callback id to its replayed counterpart. Every registration must
/// match field by field except values under callback id keys; anything else
/// means the row did not re-activate the same way and the replay is unsafe.
pub(super) fn map_replayed_activation(
    recorded: &JsActivation,
    replayed: &JsActivation,
    forward: &mut HashMap<String, String>,
) -> Result<(), String> {
    fn registrations(activation: &JsActivation) -> Value {
        json!({
            "tools": activation.tool_captures,
            "commands": activation.command_captures,
            "promptSections": activation.prompt_section_captures,
            "webRoutes": activation.web_route_captures,
            "indexTaps": activation.web_index_tap_captures,
            "llmAdapters": activation.llm_adapter_captures,
            "llmDirectories": activation.llm_directory_captures,
            "webUpgrades": activation.web_upgrade_captures,
            "agentPresets": activation.agent_preset_captures,
            "captureOrder": activation.capture_order,
            "services": activation.provided_services.keys().collect::<Vec<_>>(),
        })
    }
    fn is_callback_key(key: &str) -> bool {
        key == "callbackId" || key == "callback_id" || key.ends_with("CallbackId")
    }
    fn walk(
        path: &str,
        recorded: &Value,
        replayed: &Value,
        callback: bool,
        forward: &mut HashMap<String, String>,
    ) -> Result<(), String> {
        match (recorded, replayed) {
            (Value::String(old), Value::String(new)) if callback => {
                if old != new {
                    forward.insert(old.clone(), new.clone());
                }
                Ok(())
            }
            (Value::Object(old), Value::Object(new)) => {
                if old.len() != new.len() || old.keys().any(|key| !new.contains_key(key)) {
                    return Err(format!("{path} changed fields"));
                }
                for (key, value) in old {
                    walk(&format!("{path}.{key}"), value, &new[key], is_callback_key(key), forward)?;
                }
                Ok(())
            }
            (Value::Array(old), Value::Array(new)) => {
                if old.len() != new.len() {
                    return Err(format!("{path} has {} entries, was {}", new.len(), old.len()));
                }
                for (index, (old, new)) in old.iter().zip(new).enumerate() {
                    walk(&format!("{path}[{index}]"), old, new, callback, forward)?;
                }
                Ok(())
            }
            (old, new) if old == new => Ok(()),
            _ => Err(format!("{path} changed")),
        }
    }
    let mut mapped = HashMap::new();
    walk(
        "activation",
        &registrations(recorded),
        &registrations(replayed),
        false,
        &mut mapped,
    )?;
    forward.extend(mapped);
    Ok(())
}

/// Process-wide app activity signals that decide when an idle stop may run
/// and when to restart the worker ahead of use. The desktop shell reports
/// them; nothing else does, so other hosts never stop the worker.
pub mod signals {
    use super::*;

    struct Signals {
        inactive_since: Mutex<Option<Instant>>,
        memory_pressure: AtomicBool,
        prewarm_requests: AtomicU64,
        changed: dsh_prelude::tokio::sync::Notify,
    }

    fn signals() -> &'static Signals {
        static SIGNALS: OnceLock<Signals> = OnceLock::new();
        SIGNALS.get_or_init(|| Signals {
            inactive_since: Mutex::new(None),
            memory_pressure: AtomicBool::new(false),
            prewarm_requests: AtomicU64::new(0),
            changed: dsh_prelude::tokio::sync::Notify::new(),
        })
    }

    /// The app became active (`true`) or inactive, hidden or minimized
    /// (`false`). Becoming active also restarts a stopped worker ahead of use.
    pub fn app_active(active: bool) {
        let signals = signals();
        let mut since = signals.inactive_since.lock().expect("idle signals poisoned");
        if active {
            *since = None;
            drop(since);
            prewarm();
        } else if since.is_none() {
            *since = Some(Instant::now());
        }
    }

    /// The OS reported memory pressure: stop the idle worker now if allowed.
    pub fn memory_pressure() {
        let signals = signals();
        signals.memory_pressure.store(true, Ordering::SeqCst);
        signals.changed.notify_waiters();
    }

    /// The user started typing a message: restart a stopped worker now so
    /// the restart overlaps typing rather than the send.
    pub fn prewarm() {
        let signals = signals();
        signals.prewarm_requests.fetch_add(1, Ordering::SeqCst);
        signals.changed.notify_waiters();
    }

    /// How long the app has been inactive, if it is.
    pub fn inactive_for() -> Option<Duration> {
        signals()
            .inactive_since
            .lock()
            .expect("idle signals poisoned")
            .map(|since| since.elapsed())
    }

    /// Consume a pending memory-pressure report.
    pub fn take_memory_pressure() -> bool {
        signals().memory_pressure.swap(false, Ordering::SeqCst)
    }

    /// Monotonic count of prewarm requests.
    pub fn prewarm_requests() -> u64 {
        signals().prewarm_requests.load(Ordering::SeqCst)
    }

    /// Resolves at the next signal change.
    pub async fn changed() {
        signals().changed.notified().await;
    }
}

#[cfg(test)]
#[path = "node_worker/tests/service_probes/activation_memory.rs"]
mod activation_memory;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_resume_replay_requires_a_live_marked_generation() {
        let mut state = IdleState::default();
        let marker = json!({"generation":"11", "nativeSessionAutoResume":true});
        state.record_push("sessionAutoResume/provided", &json!({"generation":"12"}));
        assert_eq!(state.session_resume_seat, None);
        state.record_push("sessionAutoResume/provided", &marker);
        assert_eq!(state.session_resume_seat, Some((11, false)));
        state.record_push("sessionAutoResume/disposed", &marker);
        state.record_push("sessionAutoResume/provided", &marker);
        assert_eq!(state.session_resume_seat, Some((11, true)));
    }

    #[test]
    fn import_limits_replay_requires_the_native_descriptor_and_honors_withdrawal() {
        let mut state = IdleState::default();
        let active = |n| json!({"generation":n,"maxUploadBytes":33554432,"maxSessions":1000,"account":false});
        let mut invalid = active("99");
        invalid["account"] = json!(true);
        state.record_push("deepseekChatImport/provided", &invalid);
        state.record_push("deepseekChatImport/provided", &active("09"));
        assert!(state.import_limits_seat.is_none());
        state.record_push("deepseekChatImport/provided", &active("10"));
        state.record_push("deepseekChatImport/disposed", &json!({"generation":"9"}));
        assert_eq!(state.import_limits_seat, Some(active("10")));
        state.record_push("deepseekChatImport/disposed", &json!({"generation":"10"}));
        state.record_push("deepseekChatImport/provided", &active("10"));
        assert_eq!(state.import_limits_seat, Some(json!({"generation":"10","disposed":true})));
        state.record_push("deepseekChatImport/provided", &active("11"));
        assert_eq!(state.import_limits_seat, Some(active("11")));
        state.forget_run();
        assert_eq!(state.import_limits_seat, Some(active("11")), "the next worker needs it too");
    }

    #[test]
    fn upload_replay_keeps_the_latest_root_seat_or_withdrawal() {
        let mut state = IdleState::default();
        let provided = |generation| json!({"generation":generation,"agentResolverRegistered":true});
        state.record_push("fileUploads/provided", &json!({"generation":"11"}));
        assert_eq!(state.file_upload_seat, None);
        state.record_push("fileUploads/provided", &provided("10"));
        state.record_push("fileUploads/disposed", &json!({"generation":"9"}));
        assert_eq!(state.file_upload_seat, Some((10, false)));
        state.record_push("fileUploads/disposed", &json!({"generation":"10"}));
        state.record_push("fileUploads/provided", &provided("10"));
        assert_eq!(state.file_upload_seat, Some((10, true)));
        state.record_push("fileUploads/provided", &provided("11"));
        assert_eq!(state.file_upload_seat, Some((11, false)));
    }

    #[test]
    fn the_inspector_keeps_few_downloads_unless_its_row_says_otherwise() {
        let mut state = IdleState::default();
        let limit = |state: &IdleState, specifier: &str, config: Value| {
            let mut params = json!({ "id": "row", "specifier": specifier, "config": config });
            state.apply_row_config(&mut params);
            params["config"]["maxJournalBytes"].clone()
        };
        let package = "@deepseek-ai/dsh-experimental-inspector";
        let path = format!("/app/node_modules/{package}/lib/index.js");
        for specifier in [package, &path] {
            assert_eq!(limit(&state, specifier, json!({})), json!(INSPECTOR_JOURNAL_BYTES));
            assert_eq!(limit(&state, specifier, Value::Null), json!(INSPECTOR_JOURNAL_BYTES));
            assert_eq!(limit(&state, specifier, json!({ "maxJournalBytes": 7 })), json!(7));
        }
        assert_eq!(limit(&state, "@deepseek-ai/dsh-experimental-inspector-profile", json!({})), Value::Null);

        let edit = |value: Value| json!({ "id": "row", "config": { "maxJournalBytes": value } });
        state.record_push("loader/config", &edit(json!(99)));
        assert_eq!(limit(&state, package, json!({})), json!(99), "a value chosen in the app wins");
        state.record_push("loader/config", &edit(Value::Null));
        assert_eq!(limit(&state, package, json!({})), json!(INSPECTOR_JOURNAL_BYTES), "a cleared value does not");
    }

    #[test]
    fn the_inspector_profiles_stalls_only_when_its_row_asks_for_it() {
        let profiles = |specifier: &str, config: Value| {
            let mut params = json!({ "id": "row", "specifier": specifier, "config": config });
            IdleState::default().apply_row_config(&mut params);
            params["config"]["profileStalls"].clone()
        };
        let package = "@deepseek-ai/dsh-experimental-inspector";
        assert_eq!(profiles(package, json!({ "captureFetch": true })), json!(false));
        assert_eq!(profiles(package, json!({ "profileStalls": true })), json!(true));
        assert_eq!(profiles("another-plugin", json!({})), Value::Null);
    }
}
