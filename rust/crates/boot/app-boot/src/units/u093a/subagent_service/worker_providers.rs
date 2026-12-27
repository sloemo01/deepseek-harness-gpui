//! Plugin providers are registered during apply, before the agent plane is
//! installed. An activation, unlike its provider, owns its callback until the
//! worker has captured its result and released the underlying handle.
use super::*;
use dsh_cordis::js_bridge::{JsBridge, JsHostServiceHandler, NodeJsBridge};
use dsh_prelude::{serde_json, tokio};
use std::sync::Weak;

#[derive(Clone)]
pub(super) struct Entry {
    pub(super) descriptor: SubagentProviderDescriptor,
    registration: Option<String>,
    continuable: bool,
    defaults: Option<Value>,
}

impl Entry {
    pub(super) fn native(descriptor: SubagentProviderDescriptor) -> Self {
        Self {
            descriptor,
            registration: None,
            continuable: true,
            defaults: None,
        }
    }

    pub(super) fn registration(&self) -> Option<&str> {
        self.registration.as_deref()
    }

    /// Whether the host runs the children; the plugin only names the backend.
    pub(super) fn continuable(&self) -> bool {
        self.continuable
    }

    pub(super) fn snapshot(&self) -> Value {
        let provider = &self.descriptor;
        let mut facts = json!({
            "name": provider.name,
            "inheritsParentContext": provider.inherits_parent_context,
            "capabilities": {
                "agentOptions": provider.capabilities.agent_options,
                "agentPreset": provider.capabilities.agent_preset,
                "outputSchema": provider.capabilities.output_schema,
                "depthLimit": provider.capabilities.depth_limit,
            },
        });
        if self.continuable {
            facts["continuable"] = json!(true);
        }
        if let Some(id) = &self.registration {
            facts["registrationId"] = json!(id);
        }
        if let Some(defaults) = &self.defaults {
            facts["agentRouteDefaults"] = defaults.clone();
        }
        facts
    }
}

struct Handler(Weak<NativeSubagentService>);

/// Pending starts count against capacity but have no child id yet. A result
/// can settle before the worker receives the receipt, so retain the envelope
/// until the matching providerResult call, independently of tree membership.
#[derive(Default)]
pub(super) struct Runs {
    bridge: OnceLock<Weak<NodeJsBridge>>,
    external: Mutex<HashMap<String, Arc<Ticket>>>,
    /// Runs of a plugin's local backend, until the child is disposed.
    local: Mutex<HashMap<String, Weak<ChildRecord>>>,
}

pub(super) struct Ticket {
    root: Arc<Agent>,
    cancel: CancellationToken,
    child: OnceLock<SessionId>,
    result: watch::Sender<Option<Value>>,
}

impl Ticket {
    pub(super) fn cancel(&self) {
        self.cancel.cancel();
    }

    pub(super) async fn join(&self) {
        let _ = self.result.subscribe().wait_for(Option::is_some).await;
    }
}

impl Runs {
    pub(super) fn own(&self, id: &str, record: &Arc<ChildRecord>) {
        let mut runs = self.local.lock().unwrap();
        runs.retain(|_, record| record.strong_count() > 0);
        runs.insert(id.to_owned(), Arc::downgrade(record));
    }

    pub(super) fn pending(&self, root: &SessionId) -> usize {
        self.external
            .lock()
            .unwrap()
            .values()
            .filter(|t| &t.root.id() == root && t.child.get().is_none())
            .count()
    }

    pub(super) fn tree_runs(&self, root: &Arc<Agent>) -> Vec<Arc<Ticket>> {
        self.external
            .lock()
            .unwrap()
            .values()
            .filter(|t| Arc::ptr_eq(&t.root, root) && t.result.borrow().is_none())
            .cloned()
            .collect()
    }

    pub(super) fn reserve(&self, id: &str, root: &Arc<Agent>) -> Result<Arc<Ticket>, String> {
        let mut runs = self.external.lock().unwrap();
        if runs.contains_key(id) {
            return Err("duplicate provider run".into());
        }
        let ticket = Arc::new(Ticket {
            root: root.clone(),
            cancel: CancellationToken::new(),
            child: OnceLock::new(),
            result: watch::Sender::new(None),
        });
        runs.insert(id.to_owned(), ticket.clone());
        Ok(ticket)
    }

    fn forget(&self, id: &str, ticket: &Arc<Ticket>) {
        let mut map = self.external.lock().unwrap();
        if map
            .get(id)
            .is_some_and(|current| Arc::ptr_eq(current, ticket))
        {
            map.remove(id);
        }
    }
}

fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str, String> {
    value[field]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing subagent {field}"))
}

#[async_trait]
impl JsHostServiceHandler for Handler {
    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        let owner = self.0.upgrade()?;
        match service {
            "subagents/registerProvider" => Some(owner.change_provider(params, true)),
            "subagents/unregisterProvider" => Some(owner.change_provider(params, false)),
            _ => None,
        }
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(owner) = self.0.upgrade() else {
            return Ok(None);
        };
        match service {
            "subagents/startProvider" => {
                let request = &params["spec"];
                let parent = owner.exact_live_by_id(text(&request["parent"], "id")?)?;
                let identity = (text(&params, "fnId")?, text(&params, "runId")?);
                let response = match owner
                    .start_owned(parent, request.clone(), Some(identity), ChildKind::Usual)
                    .await
                {
                    Ok(mut value) => {
                        value["childId"] = value["id"].clone();
                        value
                    }
                    Err(message) => json!({"error":message, "code": error_code(&message)}),
                };
                Ok(Some(response))
            }
            "subagents/providerResult" | "subagents/disposeProviderRun" => {
                let dispose = service == "subagents/disposeProviderRun";
                owner
                    .control_run(text(&params, "runId")?, text(&params, "childId")?, dispose)
                    .await
                    .map(Some)
            }
            _ => Ok(None),
        }
    }

    fn idle_pin(&self) -> Option<String> {
        let owner = self.0.upgrade()?;
        let registered = owner
            .providers
            .lock()
            .unwrap()
            .values()
            .any(|entry| entry.registration.is_some());
        let runs = &owner.plugin_runs;
        (registered || !runs.external.lock().unwrap().is_empty())
            .then(|| "plugin subagent provider or activation is live".to_owned())
    }

    fn worker_exited(&self) {
        let Some(owner) = self.0.upgrade() else {
            return;
        };
        owner
            .providers
            .lock()
            .unwrap()
            .retain(|_, entry| entry.registration.is_none());
        for (_, ticket) in owner.plugin_runs.external.lock().unwrap().drain() {
            ticket.cancel.cancel();
            ticket
                .result
                .send_replace(Some(json!({"error":"subagent provider worker exited"})));
        }
    }
}

fn error_code(message: &str) -> &'static str {
    if message.ends_with("is draining; the operation was not admitted") {
        "DRAINING"
    } else if message.contains("changed during startup") || message.contains("not registered") {
        "PROVIDER_CHANGED"
    } else if message.contains("already live") {
        "DUPLICATE_CHILD"
    } else if message.contains("active child limit") {
        "ACTIVATION_LIMIT_REACHED"
    } else if message.contains("maximum depth") {
        "DEPTH_EXCEEDED"
    } else if message.contains("invalid subagent depth")
        || message.contains("non-negative safe integer")
    {
        "INVALID_DEPTH"
    } else if message.contains("exact live parent") {
        "UNAUTHORIZED"
    } else if message.contains("working directory") {
        "WORKING_DIRECTORY_UNAVAILABLE"
    } else if message.contains("cancelled") {
        "CANCELLED"
    } else if message.contains("does not support") || message.contains("require a") {
        "UNSUPPORTED_CAPABILITY"
    } else {
        "ACTIVATION_CLOSING"
    }
}

impl NativeSubagentService {
    pub(in super::super) fn install_provider_bridge(self: &Arc<Self>, bridge: &dyn JsBridge) {
        bridge.add_host_service_handler(Arc::new(Handler(Arc::downgrade(self))));
    }

    pub(in super::super) fn bind_provider_callbacks(&self, bridge: &Arc<NodeJsBridge>) {
        let _ = self.plugin_runs.bridge.set(Arc::downgrade(bridge));
    }

    fn change_provider(&self, params: &Value, add: bool) -> Result<Value, String> {
        let id = text(params, "fnId")?;
        let facts = if add { &params["provider"] } else { params };
        let name = text(facts, "name")?;
        let mut providers = self.providers.lock().unwrap();
        if !add {
            if providers.get(name).and_then(Entry::registration) != Some(id) {
                return Ok(Value::Null);
            }
            providers.remove(name);
        } else {
            if providers.contains_key(name) {
                return Ok(
                    json!({"ok":false,"code":"DUPLICATE_PROVIDER","message":format!("a subagent provider named \"{name}\" is already registered")}),
                );
            }
            let caps = &facts["capabilities"];
            let descriptor = SubagentProviderDescriptor {
                name: name.to_owned(),
                inherits_parent_context: facts["inheritsParentContext"] == true,
                capabilities: SubagentProviderCapabilities {
                    agent_options: caps["agentOptions"] == true,
                    agent_preset: caps["agentPreset"] == true,
                    depth_limit: caps["depthLimit"] == true,
                    output_schema: caps["outputSchema"] == true,
                },
            };
            providers.insert(
                name.to_owned(),
                Entry {
                    descriptor,
                    registration: Some(id.to_owned()),
                    continuable: facts["continuable"] == true,
                    defaults: facts.get("agentRouteDefaults").cloned(),
                },
            );
        }
        drop(providers);
        self.publish_mutation();
        Ok(if add { json!({"ok":true}) } else { Value::Null })
    }

    async fn control_run(&self, id: &str, child: &str, dispose: bool) -> Result<Value, String> {
        let runs = &self.plugin_runs;
        let local = runs.local.lock().unwrap().get(id).and_then(Weak::upgrade);
        if let Some(record) = local {
            if record.agent.id().as_str() != child {
                return Err("wrong provider activation".into());
            }
            if dispose {
                self.dispose_record(&record);
                return Ok(Value::Null);
            }
            return Ok(match record.settled_result().await {
                Ok(result) => json!({ "result": result }),
                Err(error) => json!({ "error": error }),
            });
        }
        let external = runs.external.lock().unwrap().get(id).cloned();
        if let Some(ticket) = external {
            if ticket.child.get().map(|id| id.as_str()) != Some(child) {
                return Err("wrong provider activation".into());
            }
            if dispose {
                ticket.cancel.cancel();
                return Ok(Value::Null);
            }
            let mut result = ticket.result.subscribe();
            let value = result
                .wait_for(Option::is_some)
                .await
                .map_err(|e| e.to_string())?
                .clone();
            runs.forget(id, &ticket);
            return value.ok_or_else(|| "provider result missing".into());
        }
        // The receipt remains disposable after its result was consumed;
        // never fall back to a lookup by reusable child id.
        if dispose {
            Ok(Value::Null)
        } else {
            Err("provider activation is no longer resident".into())
        }
    }

    pub(super) async fn start_plugin_run(
        self: &Arc<Self>,
        parent: Arc<Agent>,
        request: Value,
        fn_id: &str,
        run_id: &str,
        ticket: Arc<Ticket>,
    ) -> Result<Value, String> {
        let mut pending = Pending {
            runs: &self.plugin_runs,
            id: run_id,
            ticket: ticket.clone(),
            accepted: false,
        };
        let bridge = self
            .plugin_runs
            .bridge
            .get()
            .and_then(Weak::upgrade)
            .ok_or("subagent agent plane is unavailable")?;
        if request.get("childId").is_some() {
            return Err("reserved child ids require a local backend".into());
        }
        let cataloged = request["delivery"] == "parent";
        if !cataloged && request.get("name").is_some() {
            return Err("agent names require a cataloged child; caller-delivered external runs are not cataloged".into());
        }
        let reservation = if cataloged {
            let catalog = catalog_from_events(parent.inherited_event_count(), &parent.events())
                .map_err(|e| e.message)?;
            Some(
                self.names
                    .reserve(
                        parent.id().to_string(),
                        &catalog_names(&catalog),
                        request["name"].as_str(),
                    )
                    .map_err(|e| e.message)?,
            )
        } else {
            None
        };
        let name = reservation.as_ref().map(|r| r.name().to_owned());
        let path = join_agent_path(self.path_of(&parent).as_deref(), name.as_deref());
        let label = request["label"].as_str().unwrap_or("subagent").to_owned();
        let provider = request["provider"].as_str().unwrap_or_default().to_owned();
        let mut payload = request;
        let cwd = resolve_cwd(&parent, payload["cwd"].as_str())?;
        let fields = payload.as_object_mut().ok_or("missing subagent request")?;
        for field in ["provider", "delivery", "childId", "name", "signal"] {
            fields.remove(field);
        }
        fields.insert("cwd".into(), json!(cwd));
        fields.insert("parent".into(), json!({"id":parent.id()}));
        let prompt = fields
            .get("prompt")
            .ok_or("subagent activation requires prompt")?;
        // Preserve the original JSON blocks in the provider-facing request,
        // but reject malformed wire values before the plugin acquires a run.
        serde_json::from_value::<Vec<ContentBlock>>(prompt.clone())
            .map_err(|error| error.to_string())?;
        self.assert_admitting(&ticket.root)?;
        if ticket.cancel.is_cancelled() {
            return Err("subagent start cancelled".into());
        }
        let reply = invoke(
            &bridge,
            fn_id,
            json!({"op":"start","request":payload,"runId":run_id}),
            run_id,
            &ticket.cancel,
        )
        .await?;
        // A fulfilled start has transferred an execution handle. On *every*
        // admission error release it outside the admission lock.
        let admission = {
            let _permit = self.start_lock.lock().await;
            (|| -> Result<Arc<OutsideChild>, String> {
                self.assert_admitting(&ticket.root)?;
                if ticket.cancel.is_cancelled() {
                    return Err("subagent start cancelled".into());
                }
                if !self.exact_live(&parent) {
                    return Err("subagent creation requires the exact live parent agent".into());
                }
                let id = text(&reply, "id")?;
                let session_id = SessionId::from(id.to_owned());
                if self.agents.get(&session_id).is_some()
                    || self.outside_child(id).is_some()
                    || self.children.lock().unwrap().contains_key(id)
                {
                    return Err(format!("subagent session \"{id}\" is already live"));
                }
                if let Some(name) = &name {
                    parent
                        .append_event(
                            "subagent/catalog",
                            establish_external_catalog_child_data(
                                session_id.clone(),
                                dsh_prelude::chrono::Utc::now().timestamp_millis().max(0) as u64,
                                label,
                                name.clone(),
                            ),
                        )
                        .map_err(|e| e.to_string())?;
                }
                let child = Arc::new(OutsideChild {
                    id: session_id.clone(),
                    parent,
                    root_id: ticket.root.id(),
                    name: name.unwrap_or_else(|| id.to_owned()),
                    path,
                    cancel: ticket.cancel.clone(),
                    dropped: AtomicBool::new(false),
                    done: watch::Sender::new(None),
                });
                self.outside
                    .lock()
                    .unwrap()
                    .insert(id.to_owned(), child.clone());
                let _ = ticket.child.set(session_id);
                Ok(child)
            })()
        };
        drop(reservation);
        let child = match admission {
            Ok(child) => child,
            Err(error) => {
                let _ = bridge
                    .call_worker_function(run_id, vec![json!({"op":"rollback"})], None)
                    .await;
                return Err(error);
            }
        };
        pending.accepted = true;
        self.publish_mutation();
        let address = agent_address(child.path.as_deref(), child.id.as_str());
        let receipt = json!({"id":child.id,"name":address,"local":false});
        let announced =
            self.announce_run(&child.root_id, &provider, &child.parent, &child.id, false);
        let service = self.clone();
        let run_id = run_id.to_owned();
        tokio::spawn(async move {
            let mut envelope = invoke(
                &bridge,
                &run_id,
                json!({"op":"finish"}),
                &run_id,
                &ticket.cancel,
            )
            .await
            .unwrap_or_else(|error| json!({"error":error}));
            let terminal: SubagentResult = serde_json::from_value(envelope["result"].clone())
                .unwrap_or_else(|_| {
                    if envelope.get("error").is_none() {
                        envelope = json!({"error":"invalid subagent result"});
                    }
                    SubagentResult {
                        output: Vec::new(),
                        structured: None,
                        diagnostic: None,
                        stop_reason: SubagentStopReason::Error,
                    }
                });
            service.forget_outside(&child);
            if cataloged && !child.dropped.load(Ordering::SeqCst) {
                let notice =
                    create_settlement_message(child.id.clone(), &address, &terminal, false, false);
                service.tell_parent(&child.parent, child.id.as_str(), &notice);
            }
            service.announce_end(announced, &terminal);
            child.done.send_replace(Some(terminal));
            ticket.result.send_replace(Some(envelope));
        });
        Ok(receipt)
    }
}

/// Avoid holding a capacity slot on validation failure, worker failure or a
/// dropped request. Once accepted the result reader owns the ticket instead.
struct Pending<'a> {
    runs: &'a Runs,
    id: &'a str,
    ticket: Arc<Ticket>,
    accepted: bool,
}
impl Drop for Pending<'_> {
    fn drop(&mut self) {
        if !self.accepted {
            self.ticket
                .result
                .send_replace(Some(json!({"error":"subagent was not admitted"})));
            self.runs.forget(self.id, &self.ticket);
        }
    }
}

async fn invoke(
    bridge: &NodeJsBridge,
    callback: &str,
    operation: Value,
    run_id: &str,
    cancel: &CancellationToken,
) -> Result<Value, String> {
    let call = bridge.call_worker_function(callback, vec![operation], None);
    tokio::pin!(call);
    let response = tokio::select! {
        biased;
        result = &mut call => result,
        _ = cancel.cancelled() => {
            let _ = bridge.call_worker_function(run_id,vec![json!({"op":"abort"})],None).await;
            call.await
        }
    };
    response.map_err(|(message, code)| match code.as_deref() {
        Some("GONE" | "PROVIDER_CHANGED") => {
            "subagent provider changed during startup; retry the delegation".into()
        }
        _ if cancel.is_cancelled() => "subagent start cancelled".into(),
        _ => message,
    })
}

pub(super) fn resolve_cwd(parent: &Agent, requested: Option<&str>) -> Result<String, String> {
    use std::path::{Component, Path, PathBuf};
    let requested = Path::new(requested.unwrap_or_default());
    if requested.is_absolute() {
        return Ok(requested.display().to_string());
    }
    let cwd = parent
        .session()
        .working_directory()
        .filter(|path| Path::new(path).is_absolute())
        .ok_or("subagent working directory is unavailable")?;
    let mut path = PathBuf::new();
    for part in Path::new(&cwd).join(requested).components() {
        match part {
            Component::CurDir => (),
            Component::ParentDir => {
                path.pop();
            }
            _ => path.push(part),
        }
    }
    Ok(path.display().to_string())
}
