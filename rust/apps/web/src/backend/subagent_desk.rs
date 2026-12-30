//! DSH subagents for Claude Code: the tools it gets, and what they do. Every
//! subagent belongs to one chat, so none of them is a chat in the sidebar. For a
//! Claude Code outside DSH that chat only holds the subagents of its session:
//! no model runs there, and what they report is kept until Claude Code asks.
use super::*;
use dsh_api_session_controller::units::u002::wire::{ModelCatalogModel, ModelProviderGroup};
use dsh_core_agent::{Agent, units::u031b::ModelSelection as AgentModel};
use std::{sync::Weak, time::Instant};
use tokio::sync::watch;

use super::codex_subtasks::setting;

/// The most characters of answers one call gives back.
const ANSWERS: usize = 40_000;
/// The most subagents one call tells about in full.
const ROWS: usize = 20;
const MODELS: usize = 60;
pub const LONGEST_WAIT: u64 = 600;
/// How often subagents are looked at while a caller waits, besides at each end of one.
const LOOK: Duration = Duration::from_secs(2);
/// The permission of a chat that holds subagents of a program outside DSH.
/// They inherit its sandbox and cannot ask for more.
const PERMISSION: &str = "workspace-write";

/// What Claude Code is told about its tools. `inside` is for a chat in DSH, where
/// a finished subagent reports by itself.
pub fn instructions(inside: bool) -> String {
    let collect = if inside {
        "Each finished subagent sends you its answer by itself: go on with your own work or end your turn, and do not wait for it with check_subagents."
    } else {
        "Go on with your own work and collect their answers with check_subagents."
    };
    let rights = if inside {
        "asks the user for permission when its sandbox blocks something"
    } else {
        "cannot ask for permission: what its sandbox blocks fails"
    };
    format!(
        "DSH is a desktop app on this computer that runs subagents with any model set up in it, such as DeepSeek. Use these tools when the user asks for DSH, for subagents on a model you do not have, or for work to be handed to one. Start independent subagents together. When a model the user named is missing or fails, say so: do not use another one unasked. {collect} A subagent works in this session's folder, sees nothing of this conversation and {rights}. Check what it changed before you rely on it."
    )
}

/// How long check_subagents waits when the call does not say.
fn usual_wait(inside: bool) -> u64 {
    if inside { 0 } else { 300 }
}

pub fn tools(inside: bool) -> Value {
    let name = json!({ "type": "string", "description": "The name start_subagent returned." });
    let names =
        |what: &str| json!({ "type": "array", "items": { "type": "string" }, "description": what });
    let effort = json!({ "type": "string", "description": "An effort level list_models shows for that model." });
    let wait = usual_wait(inside);
    json!([
        {
            "name": "list_models",
            "description": format!("List the models subagents can use in DSH, as provider/model with their effort levels. Shows up to {MODELS}; `search` finds others."),
            "inputSchema": {
                "type": "object",
                "properties": { "search": { "type": "string", "description": "Words of the provider's or the model's name, such as `command code deepseek`." } }
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "start_subagent",
            "description": "Start one subagent in DSH. Returns at once, with the name it got; it works in the background. While all places are taken it waits for one and then starts by itself, so start as many as the work needs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Short title the user sees." },
                    "task": { "type": "string", "description": "The whole assignment: the goal, the files and facts it needs, and what to report back." },
                    "name": { "type": "string", "description": "Short name to address it by, such as `tests`. Default: made from the title." },
                    "model": { "type": "string", "description": "provider/model from list_models. Default: the model selected in DSH." },
                    "effort": effort
                },
                "required": ["title", "task"]
            }
        },
        {
            "name": "check_subagents",
            "description": "Get answers of finished subagents, and which ones still work. Without `names` it returns the answers you have not had yet.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "names": names("Only these subagents, with their latest answers in full."),
                    "wait_seconds": { "type": "integer", "minimum": 0, "maximum": LONGEST_WAIT, "default": wait, "description": "Return as soon as one of them finishes, or after this time." }
                }
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "message_subagent",
            "description": "Send a message to a subagent. One that works reads it at its next step; one that finished starts working again.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": name,
                    "message": { "type": "string" },
                    "model": { "type": "string", "description": "provider/model it uses from its next step on. Default: unchanged." },
                    "effort": effort
                },
                "required": ["name", "message"]
            }
        },
        {
            "name": "stop_subagents",
            "description": "Stop subagents. One that still waits for a place never starts. Files they changed stay.",
            "inputSchema": {
                "type": "object",
                "properties": { "names": names("The subagents to stop.") },
                "required": ["names"]
            }
        }
    ])
}

/// What a chat's log says about its last turn.
#[derive(Default)]
struct Progress {
    model: Option<String>,
    /// Permission cards and questions without an answer, by id.
    open: BTreeMap<String, String>,
    answer: Option<dsh_core::events::EventData>,
    started: bool,
    end: Option<Value>,
}

impl Progress {
    fn add(&mut self, events: &[EventEnvelope]) {
        events.iter().for_each(|event| self.apply(event));
    }

    fn apply(&mut self, event: &EventEnvelope) {
        let data = &event.data;
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let route = |value: &Value| {
            Some(format!(
                "{}/{}",
                value["provider"].as_str()?,
                value["model"].as_str()?
            ))
        };
        match event.kind.as_str() {
            "turn/start" => {
                let model = self.model.take();
                *self = Self {
                    model,
                    started: true,
                    ..Self::default()
                };
            }
            "turn/end" => {
                self.open.clear();
                self.end = Some(data["reason"].clone());
            }
            "model/selection" | "request/context" => self.model = route(data).or(self.model.take()),
            "approval/asked" => {
                self.open.insert(
                    text(&data["id"]),
                    format!("permission for {}", text(&data["toolName"])),
                );
            }
            "approval/decided" => {
                self.open.remove(&text(&data["id"]));
            }
            "tool/call" if data["name"] == "ask_user_question" => {
                let asked: Value =
                    serde_json::from_str(&text(&data["arguments"])).unwrap_or_default();
                let question = text(&asked["questions"][0]["question"]);
                self.open.insert(
                    text(&data["callId"]),
                    format!("an answer to \"{question}\""),
                );
            }
            "tool/result" => {
                let message = &data["message"];
                for id in [&message["toolCallId"], &message["source"]["callId"]] {
                    self.open.remove(&text(id));
                }
            }
            "assistant/message" => {
                if answer_blocks(data).next().is_some() {
                    self.answer = Some(data.clone());
                }
            }
            _ => {}
        }
    }

    /// Where the subagent stands, and what there is to add to it.
    fn state(&self, working: bool) -> (&'static str, Option<String>) {
        if working {
            return match self.open.values().next() {
                Some(open) => (
                    "waiting_for_user",
                    Some(format!(
                        "It waits for {open}. Only the user can answer, in DSH."
                    )),
                ),
                None => ("working", None),
            };
        }
        let Some(end) = &self.end else {
            let note = if self.started {
                "DSH was closed while it worked."
            } else {
                "It did not start."
            };
            return ("stopped", Some(note.into()));
        };
        match end["kind"].as_str().unwrap_or_default() {
            "completed" => ("finished", None),
            "max-tokens" => (
                "finished",
                Some("The answer ends early, at the model's length limit.".into()),
            ),
            "aborted" => ("stopped", None),
            "interrupted" => ("stopped", Some("It was cut off before it finished.".into())),
            _ => {
                let message = end["error"]["message"].as_str();
                (
                    "failed",
                    Some(message.unwrap_or("The model's answer failed.").into()),
                )
            }
        }
    }
}

/// The folder subagents of a program outside DSH may work in. They may write
/// anywhere inside it, so one that holds the person's whole home folder is refused.
fn project_folder(folder: &str, home: Option<&Path>) -> Result<String, RemoteFailure> {
    let refused = |reason: &str| bad_request(format!("\"{folder}\" cannot be used: {reason}"));
    if !Path::new(folder).is_absolute() {
        return Err(refused("the folder needs an absolute path"));
    }
    let real = std::fs::canonicalize(folder).map_err(|error| refused(&error.to_string()))?;
    if !real.is_dir() {
        return Err(refused("it is not a folder"));
    }
    let home = home.map(|home| std::fs::canonicalize(home).unwrap_or_else(|_| home.into()));
    if real.parent().is_none() || home.is_some_and(|home| home.starts_with(&real)) {
        return Err(refused(
            "start Claude Code in a project folder, not in one that holds the whole home folder",
        ));
    }
    Ok(real.display().to_string())
}

fn options(route: &AgentModel) -> Value {
    let mut options = json!({ "provider": route.provider, "model": route.model });
    if let Some(effort) = &route.reasoning_effort {
        options["reasoningEffort"] = json!(effort);
    }
    options
}

fn answer_blocks(data: &Value) -> impl Iterator<Item = &str> {
    data["message"]["content"].as_array().into_iter().flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .filter(|text| !text.trim().is_empty())
}

fn shortened_answer(data: Option<&dsh_core::events::EventData>, most: usize) -> (String, bool) {
    let mut chars = data.into_iter().flat_map(|data| answer_blocks(data))
        .enumerate()
        .flat_map(|(index, text)| (if index == 0 { "" } else { "\n\n" }).chars().chain(text.chars()));
    let answer = chars.by_ref().take(most).collect();
    (answer, chars.next().is_some())
}

/// How far a subagent got before its own log tells.
#[derive(Clone, Debug, PartialEq)]
enum Stage {
    /// Waits for a place, with the request that starts it.
    Waiting(Value),
    Starting,
    Started,
    Failed(String),
    /// Stopped before it started.
    Dropped,
}

struct Member {
    name: String,
    child: String,
    stage: Stage,
    /// Whether the caller has had its latest answer.
    told: bool,
}

/// The subagents of one chat, the oldest first.
#[derive(Default)]
struct Group {
    members: Vec<Member>,
    /// Messages of subagents to a caller outside DSH.
    said: Vec<String>,
    /// Whether subagents of an earlier run of DSH were added.
    recalled: bool,
}

impl Group {
    /// `wanted` as a name DSH allows, and that no other subagent here has.
    fn free_name(&self, wanted: &str) -> String {
        let mut name: String = wanted
            .to_lowercase()
            .chars()
            .map(|letter| {
                if letter.is_ascii_alphanumeric() {
                    letter
                } else {
                    '-'
                }
            })
            .collect();
        while name.contains("--") {
            name = name.replace("--", "-");
        }
        let start = name
            .find(|letter: char| letter.is_ascii_lowercase())
            .unwrap_or(name.len());
        let name: String = name[start..].chars().take(26).collect();
        let name = Some(name.trim_matches('-'))
            .filter(|name| !name.is_empty())
            .unwrap_or("agent");
        let taken =
            |name: &str| name == "lead" || self.members.iter().any(|member| member.name == name);
        std::iter::once(name.to_owned())
            .chain((2..).map(|count| format!("{name}-{count}")))
            .find(|name| !taken(name))
            .unwrap_or_default()
    }

    fn member(&mut self, name: &str) -> Result<&mut Member, RemoteFailure> {
        self.members
            .iter_mut()
            .find(|member| member.name == name)
            .ok_or_else(|| bad_request(format!("there is no subagent named \"{name}\"; check_subagents without names lists them")))
    }
}

/// Who calls the tools.
#[derive(Clone, Copy)]
pub enum Caller<'a> {
    /// A program outside DSH.
    Outside,
    /// A chat in DSH. `unread` tells whether the person wrote something there
    /// that Claude has not read yet, which it does after its calls.
    Inside {
        unread: &'a (dyn Fn() -> bool + Send + Sync),
    },
}

impl Caller<'_> {
    fn is_inside(self) -> bool {
        matches!(self, Self::Inside { .. })
    }

    fn has_unread(self) -> bool {
        matches!(self, Self::Inside { unread } if unread())
    }
}

struct NewSubagent {
    title: String,
    task: String,
    name: Option<String>,
    model: Option<String>,
    effort: Option<String>,
}

pub struct SubagentDesk {
    backend: Weak<BrowserBackend>,
    groups: SyncMutex<HashMap<String, Group>>,
    /// Held while subagents are started, which keeps their order.
    starting: tokio::sync::Mutex<()>,
    /// Told whenever a subagent started, ended or said something.
    changed: watch::Sender<()>,
    listening: std::sync::OnceLock<()>,
}

impl SubagentDesk {
    pub fn new(backend: &Arc<BrowserBackend>) -> Arc<Self> {
        Arc::new(Self {
            backend: Arc::downgrade(backend),
            groups: SyncMutex::default(),
            starting: tokio::sync::Mutex::default(),
            changed: watch::Sender::new(()),
            listening: std::sync::OnceLock::new(),
        })
    }

    /// Has the calls that wait look again, after the person wrote something.
    pub fn look(&self) {
        self.changed.send_replace(());
    }

    /// How much of its plan the account of Claude Code has used, or `None` when
    /// this DSH runs no Claude chats.
    pub async fn claude_usage(&self, fresh: bool, cached_only: bool) -> Option<Value> {
        #[cfg(unix)]
        if let Some(chats) = &self.backend().ok()?.claude_chats {
            return Some(chats.usage(fresh, cached_only).await);
        }
        let _ = (fresh, cached_only);
        None
    }

    /// Has the model menus ask Claude Code for its models again.
    pub fn models_changed(&self) {
        let Ok(backend) = self.backend() else { return };
        #[cfg(unix)]
        if let Some(chats) = &backend.claude_chats {
            chats.forget_usage();
            if let Some(events) = backend.state_event_broker() {
                events.publish_notification("claude-code/usage-invalidated", Vec::new());
            }
        }
        tokio::spawn(async move {
            #[cfg(unix)]
            if let Some(chats) = &backend.claude_chats {
                chats.forget_models().await;
            }
            let bus = backend
                .host_event_bus
                .lock()
                .ok()
                .and_then(|bus| bus.clone());
            if let Some(bus) = bus
                && let Err(error) = bus.emit("llm/models-updated", Vec::new())
            {
                tracing::debug!(error = %error.message, "could not announce the models of Claude");
            }
        });
    }

    fn backend(&self) -> Result<Arc<BrowserBackend>, RemoteFailure> {
        self.backend
            .upgrade()
            .ok_or_else(|| failure("session/agent-unavailable", "DSH is closing"))
    }

    fn service(self: &Arc<Self>) -> Result<Arc<NativeSubagentService>, RemoteFailure> {
        let service = self.backend()?.settings.subagents().ok_or_else(|| {
            failure(
                "subagent/delivery-unavailable",
                "DSH is still starting; try again in a few seconds",
            )
        })?;
        if self.listening.set(()).is_ok() {
            let desk = Arc::downgrade(self);
            service.observe_runs(move |_, name, _| {
                if name == "subagent/end"
                    && let Some(desk) = desk.upgrade()
                {
                    desk.changed.send_replace(());
                    tokio::spawn(async move { desk.fill_all().await });
                }
            });
            // Those that wait also find places when the limit is raised, from a
            // thread that may have no runtime, or when others have started.
            let desk = Arc::downgrade(self);
            let runtime = tokio::runtime::Handle::current();
            service.observe_places(move || {
                if let Some(desk) = desk.upgrade() {
                    runtime.spawn(async move { desk.fill_all().await });
                }
            });
        }
        Ok(service)
    }

    fn group<T>(&self, chat: &str, change: impl FnOnce(&mut Group) -> T) -> T {
        let mut groups = self
            .groups
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        change(groups.entry(chat.to_owned()).or_default())
    }

    async fn agent(&self, chat: &str) -> Result<Arc<Agent>, RemoteFailure> {
        let backend = self.backend()?;
        backend.refuse_trashed(chat).await?;
        backend
            .agent_host
            .resolve_agent(chat)
            .await
            .map_err(|error| internal(error.to_string()))?;
        backend.forward_live_session_events(chat);
        let live = backend
            .agent_host
            .live_registry()
            .get(&CoreSessionId::from(chat));
        live.ok_or_else(|| internal("the chat of these subagents is not open"))
    }

    /// Run one of [`tools`] for the chat `chat`, which is empty while a program
    /// outside DSH has started no subagent.
    pub async fn call(
        self: &Arc<Self>,
        chat: &str,
        caller: Caller<'_>,
        tool: &str,
        given: &Value,
    ) -> Result<Value, RemoteFailure> {
        let text = |key: &str| {
            given[key]
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let needed =
            |key: &str| text(key).ok_or_else(|| bad_request(format!("`{key}` is missing")));
        let names = || match &given["names"] {
            Value::Array(names) => names
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            Value::String(name) => vec![name.clone()],
            _ => Vec::new(),
        };
        // The person talks to the chat's own model now, which then hears the subagents.
        if caller.is_inside()
            && let Ok(service) = self.service()
        {
            service.lead_here(&CoreSessionId::from(chat));
        }
        match tool {
            "check_subagents" if chat.is_empty() => Ok(json!({ "subagents": [] })),
            "message_subagent" | "stop_subagents" if chat.is_empty() => {
                Err(bad_request("no subagent was started in this session"))
            }
            "list_models" => self.models(&text("search").unwrap_or_default()).await,
            "start_subagent" => {
                let new = NewSubagent {
                    title: needed("title")?,
                    task: needed("task")?,
                    name: text("name"),
                    model: text("model"),
                    effort: text("effort"),
                };
                self.start(chat, new).await
            }
            "check_subagents" => {
                let wait = given["wait_seconds"]
                    .as_u64()
                    .unwrap_or(usual_wait(caller.is_inside()))
                    .min(LONGEST_WAIT);
                let wait = Duration::from_secs(wait);
                self.check(chat, &names(), wait, caller).await
            }
            "message_subagent" => {
                let (name, message) = (needed("name")?, needed("message")?);
                self.say(chat, &name, message, text("model"), text("effort"))
                    .await
            }
            "stop_subagents" => {
                let names: Vec<String> = names();
                if names.is_empty() {
                    return Err(bad_request("`names` is missing"));
                }
                self.stop(chat, &names).await
            }
            _ => Err(bad_request(format!("there is no tool \"{tool}\""))),
        }
    }

    /// The models of DSH's own menu, and whether the person chose which of them agents may use.
    async fn catalog(&self) -> Result<(Vec<ModelProviderGroup>, bool), RemoteFailure> {
        let backend = self.backend()?;
        let default = backend.default_model_service.current_model();
        let mut groups = build_model_catalog(backend.model_registry.as_ref(), &default)
            .await
            .groups;
        let choice = setting(&backend.settings, "subagent-model-selection-settings");
        let allowed = choice["allowedModels"]
            .as_array()
            .filter(|_| choice["enabled"] == true);
        if let Some(allowed) = allowed {
            for group in &mut groups {
                group.models.retain(|model| {
                    allowed
                        .iter()
                        .any(|route| route["provider"] == *group.id && route["model"] == *model.id)
                });
            }
        }
        Ok((groups, allowed.is_some()))
    }

    async fn models(&self, search: &str) -> Result<Value, RemoteFailure> {
        let default = self.backend()?.default_model_service.current_model();
        let words: Vec<String> = search
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let mut lines = Vec::new();
        let (groups, narrowed) = self.catalog().await?;
        for group in groups {
            for model in &group.models {
                let mut line = format!("{}/{}: {}, {}", group.id, model.id, model.name, group.name);
                let known = line.to_lowercase();
                if !words.iter().all(|word| known.contains(word)) {
                    continue;
                }
                if let Some(reasoning) = model
                    .reasoning
                    .as_ref()
                    .filter(|reasoning| !reasoning.efforts.is_empty())
                {
                    let efforts: Vec<_> = reasoning
                        .efforts
                        .iter()
                        .map(|effort| effort.id.as_str())
                        .collect();
                    line += &format!("; effort {}", efforts.join(", "));
                    if let Some(default) = &reasoning.default_effort {
                        line += &format!(" (default {default})");
                    }
                }
                lines.push(line);
            }
        }
        let more = lines.len().saturating_sub(MODELS);
        lines.truncate(MODELS);
        let mut found = json!({ "default": format!("{}/{}", default.provider, default.model), "models": lines });
        if more > 0 {
            found["more"] = json!(format!("{more} more; narrow it down with `search`"));
        }
        if narrowed {
            found["note"] = json!(
                "The user chose which models agents may use, in DSH under Settings > Agent settings. Others are not listed."
            );
        }
        Ok(found)
    }

    /// The route `model` names: provider/model, or a model's id or name that only one provider has.
    async fn route(
        &self,
        model: Option<&str>,
        effort: Option<&str>,
    ) -> Result<Option<AgentModel>, RemoteFailure> {
        if model.is_none() && effort.is_none() {
            return Ok(None);
        }
        let default = self.backend()?.default_model_service.current_model();
        let default = format!("{}/{}", default.provider, default.model);
        let wanted = model.unwrap_or(&default);
        let (groups, _) = self.catalog().await?;
        let all = || {
            groups
                .iter()
                .flat_map(|group| group.models.iter().map(move |model| (group, model)))
        };
        let route = |(group, model): &(&ModelProviderGroup, &ModelCatalogModel)| {
            format!("{}/{}", group.id, model.id)
        };
        let exact: Vec<_> = all().filter(|found| route(found) == wanted).collect();
        let found = if exact.is_empty() {
            all()
                .filter(|(_, model)| {
                    model.id.eq_ignore_ascii_case(wanted) || model.name.eq_ignore_ascii_case(wanted)
                })
                .collect()
        } else {
            exact
        };
        let (group, model) = match found.as_slice() {
            [found] => *found,
            [] => {
                return Err(bad_request(format!(
                    "DSH has no model \"{wanted}\"; list_models shows the ones it has"
                )));
            }
            several => {
                let routes: Vec<_> = several.iter().map(route).collect();
                return Err(bad_request(format!(
                    "\"{wanted}\" is offered by several providers; name one of {}",
                    routes.join(", ")
                )));
            }
        };
        let mut chosen = AgentModel {
            provider: group.id.clone(),
            model: model.id.clone(),
            reasoning_effort: None,
        };
        if let Some(effort) = effort {
            let efforts = model
                .reasoning
                .as_ref()
                .map(|reasoning| reasoning.efforts.as_slice())
                .unwrap_or_default();
            if !efforts.iter().any(|known| known.id == effort) {
                let known: Vec<_> = efforts.iter().map(|effort| effort.id.as_str()).collect();
                let known = if known.is_empty() {
                    "none".into()
                } else {
                    known.join(", ")
                };
                return Err(bad_request(format!(
                    "{}/{} has no effort \"{effort}\"; it has: {known}",
                    group.id, model.id
                )));
            }
            chosen.reasoning_effort = Some(effort.to_owned());
        }
        Ok(Some(chosen))
    }

    /// Add the subagents the chat had before DSH was started again.
    async fn recall(self: &Arc<Self>, chat: &str) -> Result<(), RemoteFailure> {
        if self.group(chat, |group| std::mem::replace(&mut group.recalled, true)) {
            return Ok(());
        }
        let rows = self.service()?.list_descendants(chat).await;
        let rows = rows.map_err(|error| {
            self.group(chat, |group| group.recalled = false);
            internal(error)
        })?;
        self.group(chat, |group| {
            for row in rows
                .as_array()
                .into_iter()
                .flatten()
                .filter(|row| row["parentId"] == chat && row["mode"] == "continuable")
            {
                let (Some(child), Some(name)) = (row["id"].as_str(), row["name"].as_str()) else {
                    continue;
                };
                if !group.members.iter().any(|member| member.child == child) {
                    group.members.push(Member {
                        name: name.into(),
                        child: child.into(),
                        stage: Stage::Started,
                        told: true,
                    });
                }
            }
        });
        Ok(())
    }

    async fn start(self: &Arc<Self>, chat: &str, new: NewSubagent) -> Result<Value, RemoteFailure> {
        self.recall(chat).await?;
        let route = self
            .route(new.model.as_deref(), new.effort.as_deref())
            .await?;
        let child = uuid::Uuid::new_v4().to_string();
        let name = self.group(chat, |group| {
            let name = group.free_name(new.name.as_deref().unwrap_or(&new.title));
            let mut request = json!({
                "prompt": [{ "type": "text", "text": new.task }],
                "label": new.title,
                "name": name,
                "childId": child,
                "delivery": "parent",
                // The model is the caller's choice, also while DSH sends its own subtasks to Codex.
                "backend": "dsh",
            });
            if let Some(route) = &route {
                request["agentOptions"] = options(route);
            }
            group.members.push(Member {
                name: name.clone(),
                child,
                stage: Stage::Waiting(request),
                told: false,
            });
            name
        });
        self.fill(chat).await;
        self.brief(chat, &name)
    }

    /// Start waiting subagents of every chat.
    async fn fill_all(self: &Arc<Self>) {
        let waiting: Vec<String> = {
            let groups = self
                .groups
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let waits = |group: &Group| {
                group
                    .members
                    .iter()
                    .any(|member| matches!(member.stage, Stage::Waiting(_)))
            };
            groups
                .iter()
                .filter(|(_, group)| waits(group))
                .map(|(chat, _)| chat.clone())
                .collect()
        };
        for chat in waiting {
            self.fill(&chat).await;
        }
    }

    /// Start waiting subagents of `chat`, the oldest first, while there are places.
    async fn fill(self: &Arc<Self>, chat: &str) {
        let _order = self.starting.lock().await;
        loop {
            let next = self.group(chat, |group| {
                let member = group
                    .members
                    .iter_mut()
                    .find(|member| matches!(member.stage, Stage::Waiting(_)))?;
                let Stage::Waiting(request) = std::mem::replace(&mut member.stage, Stage::Starting)
                else {
                    return None;
                };
                Some((member.child.clone(), request))
            });
            let Some((child, request)) = next else { return };
            let stage = match self.begin(chat, &request).await {
                Ok(true) => Stage::Started,
                Ok(false) => Stage::Waiting(request),
                Err(error) => Stage::Failed(error.message),
            };
            let full = matches!(stage, Stage::Waiting(_));
            self.group(chat, |group| {
                if let Some(member) = group
                    .members
                    .iter_mut()
                    .find(|member| member.child == child)
                {
                    member.stage = stage;
                }
            });
            self.changed.send_replace(());
            if full {
                return;
            }
        }
    }

    /// Whether there was a place for `request`, which then has it.
    async fn begin(self: &Arc<Self>, chat: &str, request: &Value) -> Result<bool, RemoteFailure> {
        let service = self.service()?;
        let parent = self.agent(chat).await?;
        if !service.has_place(&parent) {
            return Ok(false);
        }
        // Nobody has to look at the chat of a program outside DSH.
        let started = if service.leads_elsewhere(&parent.id()) {
            service
                .start_activation(parent.clone(), request.clone())
                .await
        } else {
            service.start_asking(parent.clone(), request.clone()).await
        };
        match started {
            Ok(_) => Ok(true),
            // Another subagent of the tree took the place meanwhile.
            Err(_) if !service.may_grow(&parent) => Ok(false),
            Err(error) => Err(internal(error)),
        }
    }

    fn works(self: &Arc<Self>, member: &Member) -> bool {
        match member.stage {
            Stage::Waiting(_) | Stage::Starting => true,
            Stage::Started => self
                .service()
                .is_ok_and(|service| service.child_works(&member.child)),
            Stage::Failed(_) | Stage::Dropped => false,
        }
    }

    async fn say(
        self: &Arc<Self>,
        chat: &str,
        name: &str,
        message: String,
        model: Option<String>,
        effort: Option<String>,
    ) -> Result<Value, RemoteFailure> {
        self.recall(chat).await?;
        let route = self.route(model.as_deref(), effort.as_deref()).await?;
        // One that waits for a place reads the message with its task.
        let order = self.starting.lock().await;
        let child = self.group(chat, |group| {
            let member = group.member(name)?;
            match &mut member.stage {
                Stage::Waiting(request) => {
                    let task = request["prompt"][0]["text"].as_str().unwrap_or_default();
                    request["prompt"][0]["text"] = json!(format!("{task}\n\n{message}"));
                    if let Some(route) = &route {
                        request["agentOptions"] = options(route);
                    }
                    Ok(None)
                }
                Stage::Started | Stage::Starting => Ok(Some(member.child.clone())),
                Stage::Failed(_) | Stage::Dropped => Err(bad_request(format!(
                    "\"{name}\" never started; start a new subagent"
                ))),
            }
        })?;
        drop(order);
        if let Some(child) = child {
            let (service, sender) = (self.service()?, self.agent(chat).await?);
            if let Some(route) = route {
                service
                    .select_model(&sender, &child, &route)
                    .await
                    .map_err(internal)?;
            }
            let content = json!([{ "type": "text", "text": message }]);
            service
                .send_message(sender, &child, content)
                .await
                .map_err(internal)?;
            self.group(chat, |group| {
                group.member(name).map(|member| member.told = false)
            })?;
        }
        self.brief(chat, name)
    }

    async fn stop(self: &Arc<Self>, chat: &str, names: &[String]) -> Result<Value, RemoteFailure> {
        self.recall(chat).await?;
        let service = self.service()?;
        let mut children = Vec::new();
        let order = self.starting.lock().await;
        self.group(chat, |group| {
            names
                .iter()
                .try_for_each(|name| group.member(name).map(drop))?;
            for name in names {
                let member = group.member(name)?;
                match member.stage {
                    Stage::Waiting(_) => member.stage = Stage::Dropped,
                    Stage::Started => children.push(member.child.clone()),
                    _ => {}
                }
                member.told = true;
            }
            Ok::<_, RemoteFailure>(())
        })?;
        drop(order);
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            children.retain(|child| service.child_works(child));
            if children.is_empty() || Instant::now() >= until {
                break;
            }
            // Again each time: one whose first turn is only about to start cannot be stopped yet.
            for child in &children {
                service.interrupt_child(child).map_err(internal)?;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let working = self.group(chat, |group| {
            let asked = group
                .members
                .iter()
                .filter(|member| names.contains(&member.name));
            asked
                .filter(|member| self.works(member))
                .map(|member| member.name.clone())
                .collect::<Vec<_>>()
        });
        if !working.is_empty() {
            return Err(internal(format!(
                "still working after 10 seconds: {}",
                working.join(", ")
            )));
        }
        // Places became free.
        self.fill(chat).await;
        Ok(json!({ "stopped": names }))
    }

    /// Stop everything `chat` started, as the Stop button of the chat does.
    pub async fn stop_all(self: &Arc<Self>, chat: &str) {
        let names = self.group(chat, |group| {
            group
                .members
                .iter()
                .filter(|member| self.works(member))
                .map(|member| member.name.clone())
                .collect::<Vec<_>>()
        });
        if !names.is_empty()
            && let Err(error) = self.stop(chat, &names).await
        {
            tracing::warn!("the subagents of a stopped chat go on: {}", error.message);
        }
    }

    /// Name and state, without reading a log.
    fn brief(self: &Arc<Self>, chat: &str, name: &str) -> Result<Value, RemoteFailure> {
        self.group(chat, |group| {
            let member = group.member(name)?;
            let state = match &member.stage {
                Stage::Failed(error) => {
                    return Err(internal(format!("\"{name}\" did not start: {error}")));
                }
                Stage::Waiting(_) => "waiting_for_place",
                Stage::Dropped => "stopped",
                Stage::Started if !self.works(member) => "finished",
                Stage::Started | Stage::Starting => "working",
            };
            Ok(json!({ "name": name, "state": state }))
        })
    }

    async fn check(
        self: &Arc<Self>,
        chat: &str,
        names: &[String],
        wait: Duration,
        caller: Caller<'_>,
    ) -> Result<Value, RemoteFailure> {
        self.recall(chat).await?;
        self.group(chat, |group| {
            names
                .iter()
                .try_for_each(|name| group.member(name).map(drop))
        })?;
        let until = Instant::now() + wait;
        let mut changed = self.changed.subscribe();
        let written = loop {
            changed.borrow_and_update();
            let (news, busy) = self.group(chat, |group| {
                let asked = |member: &&Member| names.is_empty() || names.contains(&member.name);
                let (mut news, mut busy) = (!group.said.is_empty(), false);
                for member in group.members.iter().filter(asked) {
                    let works = self.works(member);
                    busy |= works;
                    news |= !works && !member.told;
                }
                (news, busy)
            });
            let rest = until.saturating_duration_since(Instant::now());
            let written = caller.has_unread();
            if written || news || !busy || rest.is_zero() {
                break written;
            }
            let _ = tokio::time::timeout(LOOK.min(rest), changed.changed()).await;
        };
        let mut told = self.tell(chat, names).await?;
        if written {
            told["user_message"] = json!(
                "The user wrote to you while you waited. You get the message next: answer it before you wait again. The subagents go on working."
            );
        }
        Ok(told)
    }

    async fn tell(self: &Arc<Self>, chat: &str, names: &[String]) -> Result<Value, RemoteFailure> {
        let mut lists: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        let mut full = Vec::new();
        let said = self.group(chat, |group| {
            for member in &group.members {
                let works = self.works(member);
                let list = match member.stage {
                    Stage::Waiting(_) => "waiting_for_place",
                    _ if works => "working",
                    _ => "finished",
                };
                if if names.is_empty() {
                    !works && !member.told
                } else {
                    names.contains(&member.name)
                } {
                    full.push((
                        member.name.clone(),
                        member.child.clone(),
                        member.stage.clone(),
                        works,
                    ));
                } else {
                    lists.entry(list).or_default().push(member.name.clone());
                }
            }
            std::mem::take(&mut group.said)
        });
        let rest = full.split_off(full.len().min(ROWS));
        let most = ANSWERS / full.len().max(1);
        let mut rows = Vec::new();
        for (name, child, stage, works) in full {
            let mut row = match stage {
                Stage::Started | Stage::Starting => self.report(&child, works, most).await?,
                Stage::Waiting(_) => json!({ "state": "waiting_for_place" }),
                Stage::Dropped => json!({ "state": "stopped" }),
                Stage::Failed(error) => json!({ "state": "failed", "note": error }),
            };
            row["name"] = json!(name);
            rows.push(row);
            if !works {
                self.group(chat, |group| {
                    group.member(&name).map(|member| member.told = true)
                })?;
            }
        }
        let mut told = json!({ "subagents": rows });
        for (list, names) in lists {
            told[list] = json!(names);
        }
        if !said.is_empty() {
            told["messages"] = json!(said);
        }
        if !rest.is_empty() {
            told["more"] = json!(format!(
                "{} more have an answer for you; call check_subagents again",
                rest.len()
            ));
        }
        Ok(told)
    }

    async fn report(
        &self,
        child: &str,
        working: bool,
        most: usize,
    ) -> Result<Value, RemoteFailure> {
        let backend = self.backend()?;
        let progress = backend.fold_session(child, Progress::default(), Progress::add).await?;
        let (state, note) = progress.state(working);
        let (answer, cut) = shortened_answer(progress.answer.as_ref(), most);
        let mut report = json!({ "state": state });
        if let Some(model) = &progress.model {
            report["model"] = json!(model);
        }
        if let Some(note) = note {
            report["note"] = json!(note);
        }
        if !answer.is_empty() {
            report["answer"] = json!(answer);
        }
        if cut {
            report["answer_cut"] =
                json!("Ask check_subagents for this name alone to get more of it.");
        }
        Ok(report)
    }

    /// Whether `chat` can still hold subagents: it was not deleted.
    pub async fn has_chat(&self, chat: &str) -> Result<bool, RemoteFailure> {
        let backend = self.backend()?;
        if backend.trash.contains(chat) {
            return Ok(false);
        }
        match backend.require_session(chat).await {
            Ok(_) => Ok(true),
            Err(error) if error.code == "session/not-found" => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Keep what subagents say to `chat` for the program outside DSH that started them.
    pub fn hold(self: &Arc<Self>, chat: &str) -> Result<(), RemoteFailure> {
        let (desk, id) = (Arc::downgrade(self), chat.to_owned());
        self.service()?
            .lead_elsewhere(CoreSessionId::from(chat), move |message| {
                let Some(desk) = desk.upgrade() else { return };
                let message = message.as_value();
                // How a subagent ended is told with its answer.
                if message["source"]["kind"] != "subagent-settled" {
                    let blocks = message["content"].as_array().into_iter().flatten();
                    let text: Vec<_> = blocks.filter_map(|block| block["text"].as_str()).collect();
                    desk.group(&id, |group| group.said.push(text.join("\n")));
                    desk.changed.send_replace(());
                }
            });
        Ok(())
    }

    /// Make the chat that holds the subagents of one session of `from`.
    pub async fn open_chat(
        self: &Arc<Self>,
        from: &str,
        folder: &str,
    ) -> Result<String, RemoteFailure> {
        let backend = self.backend()?;
        let folder = project_folder(
            folder,
            std::env::var_os("HOME").map(PathBuf::from).as_deref(),
        )?;
        let title = Path::new(&folder)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let workspace = backend
            .workspace_create(WorkspaceCreateRequest { path: folder })
            .await?;
        let workspace_id = workspace["workspace"]["workspaceId"]
            .as_str()
            .map(Into::into);
        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id,
                cwd: None,
                session_id: None,
                agent_preset: None,
            })
            .await?;
        let chat = created["sessionId"]
            .as_str()
            .ok_or_else(|| internal("the new chat has no id"))?
            .to_owned();
        self.confine(&backend, &chat)?;
        let title = format!("{from}: {}", title.unwrap_or_default());
        let named = SessionRenameRequest {
            session_id: chat.as_str().into(),
            title,
        };
        if let Err(error) = backend.session_rename(named).await {
            tracing::warn!("the chat for subagents was not named: {}", error.message);
        }
        // It was announced as an empty chat, which a new conversation would take.
        if let Some(session) = backend
            .runtime
            .materialized_session(&CoreSessionId::from(chat.as_str()))
        {
            backend.emit_session_added(&session);
        }
        self.hold(&chat)?;
        Ok(chat)
    }

    /// Write the sandbox into the chat's own log, which is where its subagents take it from.
    fn confine(&self, backend: &BrowserBackend, chat: &str) -> Result<(), RemoteFailure> {
        let session = backend.live_permission_session(&CoreSessionId::from(chat));
        let session = session.ok_or_else(|| internal("the new chat is not open"))?;
        backend
            .permission_presets()?
            .set(session.as_ref(), PERMISSION)
            .map_err(|error| internal(format!("the chat's permission was not set: {error}")))?;
        let live = backend
            .agent_host
            .live_registry()
            .get(&CoreSessionId::from(chat));
        let written = live.is_some_and(|agent| {
            let modes = agent
                .events()
                .into_iter()
                .filter(|event| event.kind == "sandbox/mode");
            modes
                .last()
                .is_some_and(|event| event.data["mode"] == PERMISSION)
        });
        written
            .then_some(())
            .ok_or_else(|| internal("the chat's sandbox was not written down"))
    }
}

#[cfg(test)]
#[path = "subagent_desk_tests.rs"]
mod tests;
