//! Conversations as the phone's threads: lists, pages and restored history.
use super::*;
use crate::{
    config,
    history::{self, Lineage, Order, Scope},
    paths::same_path,
    rpc::{log, warn},
    turns::{Item, Pictures, Thread, attachment, images, project, recent, typed, typed_images},
};
use base64::{Engine, engine::general_purpose::STANDARD};

const RESUME_TURNS: u64 = 5;
const PICTURES: usize = 12;
const READ_PICTURE: Duration = Duration::from_secs(10);
const PUBLISH_PICTURE: Duration = Duration::from_secs(20);
const VIEWS: [&str; 3] = ["full", "summary", "notLoaded"];

fn number(value: &Value) -> Option<f64> {
    value.as_f64()
}
fn project_of(workspaces: &[Value], id: &str) -> Value {
    let holds = |entry: &&Value| entry["sessionIds"].as_array().is_some_and(|ids| ids.iter().any(|held| held == id));
    workspaces.iter().find(holds).map_or(Value::Null, |entry| entry["id"].clone())
}
/// What the person typed into a message the phone shows.
fn shown_text(item: &Value) -> String {
    let parts = item["content"].as_array().into_iter().flatten().filter(|part| part["type"] == "text");
    parts.filter_map(|part| part["text"].as_str()).collect()
}
fn shown_pictures(item: &Value) -> usize {
    item["content"].as_array().into_iter().flatten().filter(|part| part["type"] == "image").count()
}

impl State {
    /// Recognise the message a phone sent among the conversation's own, so it
    /// keeps the id the phone knows.
    pub(super) fn reconcile(&mut self, id: &str, message: &Value) {
        let Some(live) = self.running.get_mut(id) else { return };
        let (Some(user), Some(committed)) = (&live.user, message["id"].as_str()) else { return };
        if live.committed || live.prior.contains(committed) || message["role"] != "user" {
            return;
        }
        if typed(message) != crate::turns::visible(&shown_text(user)) || typed_images(message).len() != shown_pictures(user) {
            return;
        }
        live.committed = true;
        let key = shown_key(id, committed);
        self.shown.set(key.clone(), user["id"].as_str().unwrap_or("").into());
        self.shown_turns.set(key.clone(), live.turn.id.clone());
        if let Some(submission) = user["clientId"].as_str() {
            self.submissions.set(key, submission.into());
        }
    }
    fn with_shown_ids(&self, id: &str, mut turns: Vec<Turn>) -> Vec<Turn> {
        for turn in &mut turns {
            if let Some(shown) = self.shown_turns.get(&shown_key(id, &turn.id)) {
                turn.id.clone_from(shown);
            }
            for item in &mut turn.items {
                let key = shown_key(id, item.id());
                if let Some(shown) = self.shown.get(&key) {
                    item.value["id"] = json!(shown);
                    if item.is("userMessage") {
                        item.value["clientId"] = json!(self.submissions.get(&key));
                    }
                }
            }
        }
        turns
    }
    /// The turns with the running one as the phone should see it now: what is
    /// committed, and the reply still being written.
    fn with_live(&self, id: &str, turns: Vec<Turn>) -> Vec<Turn> {
        let mut turns = self.with_shown_ids(id, turns);
        let Some(live) = self.running.get(id) else { return turns };
        let writing = live.writing.as_ref().map(|writing| Item::message(&writing.id, &writing.text));
        let ours = live.user.as_ref().is_some_and(|user| {
            turns.last().and_then(|turn| turn.items.first()).filter(|first| first.is("userMessage")).is_some_and(|first| {
                user["id"] == first.id() || !live.prior.contains(first.id()) && shown_text(&first.value) == shown_text(user)
            })
        });
        let mut items: Vec<Item> = match &live.user {
            Some(user) => vec![Item::new(user.clone())],
            None => live.turn.items.clone(),
        };
        if ours {
            items.extend(turns.pop().into_iter().flat_map(|turn| turn.items.into_iter().skip(1)));
        }
        items.extend(writing);
        turns.push(Turn { items, ..Turn::new(live.turn.id.clone(), live.turn.started) });
        turns
    }
}

/// A conversation's history, ready to be paged.
struct Snapshot {
    conversation: Arc<Conversation>,
    ranges: Arc<Vec<Entry>>,
    outline: Vec<Turn>,
}
struct Initial {
    limit: u64,
    order: Order,
    view: &'static str,
}
fn initial(value: &Value) -> Result<Option<Initial>, Fault> {
    if value.is_null() {
        return Ok(None);
    }
    if !value.is_object() {
        return Err(Fault::invalid("Invalid initial turns page"));
    }
    let limit = match &value["limit"] {
        Value::Null => RESUME_TURNS,
        limit => limit
            .as_u64()
            .filter(|limit| (1..=100).contains(limit))
            .ok_or_else(|| Fault::invalid("History page limit must be between 1 and 100"))?,
    };
    let order = match value["sortDirection"].as_str() {
        None if value["sortDirection"].is_null() => Order::Newest,
        Some("desc") => Order::Newest,
        Some("asc") => Order::Oldest,
        _ => return Err(Fault::invalid("Invalid history sort direction")),
    };
    let view = if value["itemsView"].is_null() { "summary" } else { view(&value["itemsView"])? };
    Ok(Some(Initial { limit: limit.min(RESUME_TURNS), order, view }))
}
fn view(value: &Value) -> Result<&'static str, Fault> {
    let found = VIEWS.into_iter().find(|view| value == view);
    found.ok_or_else(|| Fault::invalid("Invalid turn items view"))
}

impl Bridge {
    /// The settings a thread answer carries.
    pub(super) fn settings(&self, id: Option<&str>, conversation: Option<&Conversation>) -> Value {
        let current = id.and_then(|id| self.catalog.selection(id, conversation.and_then(|c| c.model.as_ref())));
        let preset = id.and_then(|id| self.dsh.permission(id)).unwrap_or_default();
        let cwd = conversation.and_then(|conversation| conversation.cwd.as_deref()).filter(|cwd| !cwd.is_empty());
        json!({
            "activePermissionProfile": null, "approvalsReviewer": "user", "cwd": cwd.unwrap_or(""),
            "approvalPolicy": if preset == "danger-full-access" { "never" } else { "on-request" },
            "initialTurnsPage": null, "instructionSources": [], "itemsBackwardsCursor": null, "turnsBackwardsCursor": null,
            "model": current.as_ref().map_or_else(|| "dsh/default".into(), Selection::key),
            "modelProvider": current.as_ref().map_or("dsh", |current| &current.provider),
            "multiAgentMode": "explicitRequestOnly", "reasoningEffort": current.as_ref().and_then(|c| c.effort.as_ref()),
            "runtimeWorkspaceRoots": cwd.into_iter().collect::<Vec<_>>(), "sandbox": config::sandbox(&preset, cwd),
            "serviceTier": id.and_then(|id| crate::catalog::tier_of(self.dsh.speed(id).as_deref())),
        })
    }

    /// The pictures of these messages, newest first: people's own and tools'
    /// share twelve places, at least six each when both want them.
    pub(super) async fn pictures(&self, id: &str, messages: &[Value], stop: &CancellationToken) -> Pictures {
        fn newest<'a>(blocks: Vec<&'a Value>) -> Vec<(&'a str, &'a Value)> {
            let mut seen = HashSet::new();
            let blocks = blocks.into_iter().rev().filter_map(|block| Some((attachment(block)?, block)));
            blocks.filter(|(id, _)| seen.insert(*id)).take(PICTURES).collect()
        }
        let own = newest(messages.iter().flat_map(typed_images).collect());
        let tools = newest(messages.iter().filter(|message| message["role"] == "tool").flat_map(images).collect());
        let half = PICTURES / 2;
        let (first, rest) = (own.iter().take(half).chain(tools.iter().take(half)), own.iter().skip(half).chain(tools.iter().skip(half)));
        let mut seen = HashSet::new();
        let wanted = first.chain(rest).filter(|(id, _)| seen.insert(*id)).take(PICTURES);
        let read = wanted.map(async |(name, block)| {
            let reading = tokio::time::timeout(READ_PICTURE, self.dsh.picture(id, &block["attachment"]));
            let Ok(Ok((media, data))) = reading.await else {
                warn("image read failed", json!({ "attachmentId": name }));
                return None;
            };
            let asset = tokio::time::timeout(PUBLISH_PICTURE, self.dsh.publish(&media, &data)).await.ok().flatten();
            Some(((*name).to_owned(), format!("data:{media};base64,{}", STANDARD.encode(&data)), asset))
        });
        let read = futures::future::join_all(read);
        let read = tokio::select! { _ = stop.cancelled() => vec![], read = read => read };
        let mut pictures = Pictures::default();
        for (name, url, asset) in read.into_iter().flatten() {
            pictures.assets.extend(asset.map(|asset| (name.clone(), asset)));
            pictures.urls.insert(name, url);
        }
        pictures
    }
    fn reconcile_all(&self, id: &str, messages: &[Value]) {
        let mut state = self.state();
        if state.running.get(id).is_some_and(|live| live.user.is_some() && !live.committed) {
            messages.iter().for_each(|message| state.reconcile(id, message));
        }
    }

    /// Open a conversation with everything in it.
    pub(super) async fn open_thread(
        &self,
        id: &str,
        phone: Option<&Phone>,
        stop: &CancellationToken,
    ) -> Result<(Arc<Conversation>, Value), Fault> {
        self.dsh.open(id).await?;
        self.subscribe(id, phone);
        self.catalog.ensure().await;
        let conversation = self.dsh.read(id).await?;
        let messages = &conversation.messages;
        let pictures = self.pictures(id, messages, stop).await;
        let turns = project(messages, conversation.created, &pictures, conversation.cwd.as_deref(), false);
        self.reconcile_all(id, messages);
        let preview = messages.iter().map(typed).find(|text| !text.is_empty());
        let workspaces = self.dsh.workspaces();
        let state = self.state();
        let turns: Vec<Value> = state.with_live(id, turns).iter().map(Turn::full).collect();
        log("history restore completed", json!({ "threadId": id, "items": messages.len(), "turns": turns.len() }));
        let thread = Thread {
            id: id.into(),
            cwd: conversation.cwd.clone(),
            created: conversation.created,
            running: state.running.contains_key(id),
            project: project_of(&workspaces, id),
            source: state.sources.get(id).cloned(),
            preview: Some(preview.map(|text| crate::rpc::clip(&text, 200).to_owned()).unwrap_or_default()),
            turns,
            ..Thread::default()
        };
        drop(state);
        Ok((conversation, thread.json()))
    }

    async fn snapshot(&self, id: &str) -> Result<Snapshot, Fault> {
        let conversation = self.dsh.read(id).await?;
        let held = self.state().indexes.get(id).filter(|(revision, _)| *revision == conversation.revision).cloned();
        let ranges = match held {
            Some((_, ranges)) => ranges,
            None => {
                let turns = project(
                    &conversation.messages,
                    conversation.created,
                    &Pictures::default(),
                    conversation.cwd.as_deref(),
                    true,
                );
                let ranges = Arc::new(history::index(&conversation.messages, turns));
                self.state().indexes.set(id.into(), (conversation.revision, ranges.clone()));
                ranges
            }
        };
        self.reconcile_all(id, &conversation.messages);
        let outline = self.state().with_live(id, ranges.iter().map(|range| range.turn.clone()).collect());
        Ok(Snapshot { conversation, ranges, outline })
    }
    /// The chosen turns of a snapshot with their whole contents.
    async fn render(&self, id: &str, snapshot: &Snapshot, wanted: &[String], stop: &CancellationToken) -> Vec<Turn> {
        let conversation = &snapshot.conversation;
        let ranges: Vec<&Entry> = {
            let state = self.state();
            let shown = |range: &&Entry| {
                let name = state.shown_turns.get(&shown_key(id, &range.turn.id)).unwrap_or(&range.turn.id);
                wanted.contains(name)
            };
            snapshot.ranges.iter().filter(shown).collect()
        };
        let messages: Vec<Value> =
            ranges.iter().flat_map(|range| conversation.messages[range.from..range.to].iter().cloned()).collect();
        let pictures = self.pictures(id, &messages, stop).await;
        let turns = ranges.iter().flat_map(|range| {
            let messages = &conversation.messages[range.from..range.to];
            project(messages, conversation.created, &pictures, conversation.cwd.as_deref(), true)
        });
        let turns: Vec<Turn> = turns.collect();
        let state = self.state();
        let live = state.running.get(id).is_some_and(|live| wanted.contains(&live.turn.id));
        let turns = if live { state.with_live(id, turns) } else { state.with_shown_ids(id, turns) };
        let mut held: HashMap<String, Turn> = turns.into_iter().map(|turn| (turn.id.clone(), turn)).collect();
        wanted.iter().filter_map(|name| held.remove(name)).collect()
    }

    /// The first entry a page by number counts from, when the phone began one.
    fn offset_start(&self, phone: &Phone, key: &str, params: &Value, branch: &str) -> Result<Option<String>, Fault> {
        let numbered = params["cursor"].as_str().is_some_and(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()));
        let held = numbered.then(|| self.state().offsets.get(&(phone.id().into(), key.into())).cloned()).flatten();
        match held {
            Some((_, held)) if held != branch => {
                Err(Fault::invalid("History has changed. Resume the thread before requesting more items."))
            }
            held => Ok(held.map(|(first, _)| first)),
        }
    }
    fn remember_offset(&self, phone: &Phone, key: String, params: &Value, first: Option<&String>, branch: &str) {
        if let (true, Some(first)) = (params["cursor"].is_null(), first) {
            let mut state = self.state();
            if state.offsets.len() >= 1000 {
                state.offsets.clear();
            }
            state.offsets.insert((phone.id().into(), key), (first.clone(), branch.into()));
        }
    }

    pub(super) async fn list_turns(&self, params: &Value, phone: &Phone, stop: &CancellationToken) -> Result<Value, Fault> {
        if !params["itemsView"].is_null() {
            view(&params["itemsView"])?;
        }
        let id = thread_id(params)?;
        let snapshot = self.snapshot(id).await?;
        self.turn_page(id, params, &snapshot, phone, stop).await
    }
    async fn turn_page(
        &self,
        id: &str,
        params: &Value,
        snapshot: &Snapshot,
        phone: &Phone,
        stop: &CancellationToken,
    ) -> Result<Value, Fault> {
        let key = json!([id, "turns", params["sortDirection"].as_str().unwrap_or("desc")]).to_string();
        let branch = &snapshot.conversation.branch;
        let ids: Vec<String> = snapshot.outline.iter().map(|turn| turn.id.clone()).collect();
        let from = self.offset_start(phone, &key, params, branch)?;
        let lineage = Lineage { branch: Some(branch), offset_from: from.as_deref() };
        let page = history::page(&ids, params, Scope::turns(id), Order::Newest, |_| true, lineage)?;
        let chosen: Vec<String> = page.at.iter().map(|at| ids[*at].clone()).collect();
        let view = if params["itemsView"].is_null() { "full" } else { view(&params["itemsView"])? };
        let data: Vec<Value> = if view == "full" {
            self.render(id, snapshot, &chosen, stop).await.iter().map(Turn::full).collect()
        } else {
            let turns = page.at.iter().map(|at| {
                let mut turn = snapshot.outline[*at].clone();
                turn.items.retain(|item| item.is("userMessage") || item.is("agentMessage"));
                turn.items.iter_mut().for_each(|item| item.value = history::summary(&item.value));
                turn.json(view)
            });
            turns.collect()
        };
        self.remember_offset(phone, key, params, chosen.first(), branch);
        log("history page completed", json!({ "threadId": id, "type": view, "turns": data.len() }));
        Ok(json!({ "data": data, "nextCursor": page.next, "backwardsCursor": page.back }))
    }
    pub(super) async fn list_items(&self, params: &Value, phone: &Phone, stop: &CancellationToken) -> Result<Value, Fault> {
        let id = thread_id(params)?;
        let wanted_turn = match &params["turnId"] {
            Value::Null => None,
            Value::String(turn) if !turn.is_empty() => Some(turn.as_str()),
            _ => return Err(Fault::invalid("turnId must be nonempty")),
        };
        let snapshot = self.snapshot(id).await?;
        if wanted_turn.is_some_and(|wanted| !snapshot.outline.iter().any(|turn| turn.id == wanted)) {
            return Err(Fault::invalid("Turn not found"));
        }
        let mut items: Vec<(String, String)> = snapshot
            .outline
            .iter()
            .flat_map(|turn| turn.items.iter().map(|item| (turn.id.clone(), item.id().to_owned())))
            .collect();
        let mut asked = params.clone();
        if let Value::Object(anchor) = &params["cursor"] {
            let name = anchor.get("itemId").and_then(Value::as_str).filter(|name| !name.is_empty());
            let typed = anchor.get("type").is_some_and(|kind| kind == "item");
            let (Some(name), Some(turn), true) = (name, wanted_turn, typed) else {
                return Err(Fault::invalid("An item anchor requires a turnId and itemId"));
            };
            let at = items.iter().position(|(held, item)| item == name && held == turn);
            let at = at.ok_or_else(|| Fault::invalid("Item anchor not found in this turn"))?;
            if params["sortDirection"] == "desc" { items.truncate(at) } else { drop(items.drain(..=at)) }
            asked["cursor"] = Value::Null;
        }
        let order = params["sortDirection"].as_str().unwrap_or("asc");
        let key = json!([id, "items", order, wanted_turn.unwrap_or("")]).to_string();
        let branch = &snapshot.conversation.branch;
        let from = self.offset_start(phone, &key, params, branch)?;
        let ids: Vec<String> = items.iter().map(|(turn, item)| json!([turn, item]).to_string()).collect();
        let accept = |at: usize| wanted_turn.is_none_or(|wanted| items[at].0 == wanted);
        let lineage = Lineage { branch: Some(branch), offset_from: from.as_deref() };
        let scope = Scope::items(id, wanted_turn.unwrap_or(""));
        let page = history::page(&ids, &asked, scope, Order::Oldest, accept, lineage)?;
        let chosen: HashSet<&str> = page.at.iter().map(|at| items[*at].0.as_str()).collect();
        let turns = snapshot.outline.iter().map(|turn| &turn.id).filter(|turn| chosen.contains(turn.as_str()));
        let rendered = self.render(id, &snapshot, &turns.cloned().collect::<Vec<_>>(), stop).await;
        self.remember_offset(phone, key, params, page.at.first().map(|at| &ids[*at]), branch);
        let data: Vec<Value> = page
            .at
            .iter()
            .filter_map(|at| {
                let (turn, name) = &items[*at];
                let item = rendered.iter().find(|held| held.id == *turn)?.items.iter().find(|item| item.id() == name)?;
                Some(json!({ "turnId": turn, "item": item.value, "startedAt": null, "completedAt": null }))
            })
            .collect();
        Ok(json!({ "data": data, "nextCursor": page.next, "backwardsCursor": page.back }))
    }

    pub(super) async fn resume(&self, params: &Value, phone: &Phone, stop: &CancellationToken) -> Result<Value, Fault> {
        let id = thread_id(params)?;
        let first = initial(&params["initialTurnsPage"])?;
        if first.is_none() && params["excludeTurns"] != true {
            let (conversation, thread) = self.open_thread(id, Some(phone), stop).await?;
            return Ok(with(self.settings(Some(id), Some(&conversation)), json!({ "thread": thread })));
        }
        let mut thread = self.metadata(id).await?;
        self.dsh.open(id).await?;
        self.subscribe(id, Some(phone));
        self.catalog.ensure().await;
        let conversation = self.dsh.read(id).await?;
        let snapshot = if first.as_ref().is_some_and(|first| first.order == Order::Oldest) {
            self.snapshot(id).await?
        } else {
            // One turn more than the page holds, for the cursor into the rest.
            let limit = first.as_ref().map_or(1, |first| first.limit) as usize + 1;
            let kept = recent(&conversation.messages, limit);
            let skipped = conversation.messages.len() - kept.len();
            let cwd = conversation.cwd.as_deref();
            let mut ranges = history::index(kept, project(kept, conversation.created, &Pictures::default(), cwd, true));
            for range in &mut ranges {
                (range.from, range.to) = (range.from + skipped, range.to + skipped);
            }
            self.reconcile_all(id, kept);
            let outline = self.state().with_live(id, ranges.iter().map(|range| range.turn.clone()).collect());
            Snapshot { conversation: conversation.clone(), ranges: Arc::new(ranges), outline }
        };
        let branch = Some(snapshot.conversation.branch.as_str());
        let last = snapshot.outline.iter().rfind(|turn| turn.status != "inProgress");
        let item = last.and_then(|turn| Some(json!([turn.id, turn.items.last()?.id()]).to_string()));
        let page = match &first {
            Some(first) => {
                let order = if first.order == Order::Oldest { "asc" } else { "desc" };
                let asked = json!({ "limit": first.limit, "sortDirection": order, "itemsView": first.view });
                self.turn_page(id, &asked, &snapshot, phone, stop).await?
            }
            None => Value::Null,
        };
        if let Some(cwd) = &conversation.cwd {
            thread["cwd"] = json!(cwd);
        }
        thread["historyMode"] = json!("paginated");
        let more = json!({
            "thread": thread, "initialTurnsPage": page,
            "turnsBackwardsCursor": history::newest(last.map(|turn| turn.id.as_str()), Scope::turns(id), branch),
            "itemsBackwardsCursor": history::newest(item.as_deref(), Scope::items(id, ""), branch),
        });
        Ok(with(self.settings(Some(id), Some(&conversation)), more))
    }

    fn row(&self, item: &Value, project: Value) -> Value {
        let title = item["projections"]["values"]["title"].as_str().or(item["title"].as_str());
        Thread {
            id: item["sessionId"].as_str().unwrap_or("").into(),
            cwd: item["cwd"].as_str().map(str::to_owned),
            created: number(&item["createdAt"]).or_else(|| number(&item["updatedAt"])),
            updated: number(&item["updatedAt"]),
            running: item["running"] == true,
            title: title.map(str::to_owned),
            project,
            ..Thread::default()
        }
        .json()
    }
    pub(super) async fn metadata(&self, id: &str) -> Result<Value, Fault> {
        let list = self.dsh.call("session/list", json!({})).await?;
        let mut items = list["items"].as_array().into_iter().flatten();
        let item = items.find(|item| item["sessionId"] == id && item["origin"] != "subagent");
        Ok(self.row(item.ok_or_else(|| Fault::no_thread(id))?, project_of(&self.dsh.workspaces(), id)))
    }
    /// The conversations a phone asks for, with the passage DSH found in each
    /// for the search term.
    pub(super) async fn listed(&self, params: &Value) -> Result<(Vec<Value>, HashMap<String, Value>), Fault> {
        let list = self.dsh.call("session/list", json!({})).await?;
        let workspaces = self.dsh.workspaces();
        let archived: HashSet<String> = self.dsh.archived().into_iter().collect();
        let excluded = |id: &str| params["excludedThreadIds"].as_array().is_some_and(|ids| ids.iter().any(|held| held == id));
        let folders: Vec<&str> = match &params["cwd"] {
            Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
            value => value.as_str().into_iter().collect(),
        };
        let projects: HashMap<&str, &Value> = workspaces
            .iter()
            .rev()
            .flat_map(|entry| {
                let ids = entry["sessionIds"].as_array().into_iter().flatten().filter_map(Value::as_str);
                ids.map(move |id| (id, &entry["id"]))
            })
            .collect();
        let mut snippets = HashMap::new();
        let term = params["searchTerm"].as_str().unwrap_or("").trim();
        // Without DSH's own search the titles are still matched.
        if !term.is_empty()
            && let Ok(found) = self.dsh.call("session/search", json!({ "query": term })).await
        {
            for hit in found["items"].as_array().into_iter().flatten() {
                snippets.insert(hit["sessionId"].as_str().unwrap_or("").to_owned(), hit["snippet"].clone());
            }
        }
        let rows = list["items"].as_array().into_iter().flatten().filter_map(|item| {
            let id = item["sessionId"].as_str()?;
            let project = projects.get(id).copied();
            let shown = item["origin"] != "subagent"
                && item["blank"] != true
                && archived.contains(id) == (params["archived"] == true)
                && !excluded(id)
                && (folders.is_empty() || item["cwd"].as_str().is_some_and(|cwd| folders.contains(&cwd)))
                && (!params["projectId"].is_string() || project == Some(&params["projectId"]));
            shown.then(|| self.row(&with(item.clone(), json!({ "createdAt": item["updatedAt"] })), project.cloned().unwrap_or(Value::Null)))
        });
        Ok((rows.collect(), snippets))
    }

    /// Start a conversation in the project or folder the phone names.
    pub(super) async fn create(&self, params: &Value, phone: &Phone, stop: &CancellationToken) -> Result<Value, Fault> {
        // The phone sends a folder it made up under a home of its own; only one
        // that exists here is used.
        let cwd = params["cwd"].as_str().and_then(crate::paths::local_folder).map(|path| path.display().to_string());
        let workspaces = self.dsh.workspaces();
        let project = workspaces.iter().find(|entry| params["projectId"].is_string() && entry["id"] == params["projectId"]);
        let here = |entry: &&Value| cwd.as_deref().is_some_and(|cwd| entry["path"].as_str().is_some_and(|path| same_path(path, cwd)));
        let folder = || cwd.as_ref().map_or_else(|| json!({}), |cwd| json!({ "cwd": cwd }));
        let create = async |request: Value| self.dsh.call("session/create", request).await;
        let created = if let Some(project) = project {
            create(json!({ "workspaceId": project["id"] })).await?
        } else if let Some(workspace) = workspaces.iter().find(here) {
            match create(json!({ "workspaceId": workspace["id"] })).await {
                Ok(created) => created,
                Err(_) => create(folder()).await?,
            }
        } else {
            create(folder()).await?
        };
        let id = created["sessionId"].as_str().ok_or_else(|| Fault::internal("DSH created no conversation"))?;
        if let Some(source) = params["threadSource"].as_str().filter(|source| !source.is_empty()) {
            self.state().sources.set(id.into(), crate::rpc::clip(source, 64).into());
        }
        // A new chat that names no model starts as the phone last saved it.
        let saved = self.config.read();
        let mut picks = params.clone();
        for (key, saved) in [("model", &saved["model"]), ("effort", &saved["model_reasoning_effort"])] {
            if picks[key].is_null() {
                picks[key] = saved.clone();
            }
        }
        self.begin(id, &picks, phone, stop).await
    }
    pub(super) async fn fork(&self, params: &Value, phone: &Phone, stop: &CancellationToken) -> Result<Value, Fault> {
        let forked = self.dsh.call("session/fork", json!({ "sessionId": thread_id(params)? })).await?;
        let id = forked["sessionId"].as_str().ok_or_else(|| Fault::internal("DSH created no conversation"))?;
        self.begin(id, params, phone, stop).await
    }
    async fn begin(&self, id: &str, picks: &Value, phone: &Phone, stop: &CancellationToken) -> Result<Value, Fault> {
        self.dsh.open(id).await?;
        let recorded = self.dsh.read(id).await?;
        self.catalog.apply(id, recorded.model.as_ref(), picks).await?;
        let (conversation, thread) = self.open_thread(id, Some(phone), stop).await?;
        self.state().emit(id, "thread/started", json!({ "thread": thread }));
        Ok(with(self.settings(Some(id), Some(&conversation)), json!({ "thread": thread })))
    }
}
