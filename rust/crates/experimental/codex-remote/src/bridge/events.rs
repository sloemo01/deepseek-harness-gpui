//! What DSH does, as the phones that have the conversation open see it, and
//! the questions DSH asks them while one of them drives a turn.
use super::*;
use crate::{
    rpc::{clip, log},
    turns::{Item, Pictures, arguments, finish_tool, images, new_id, project},
};

/// One committed entry of a conversation's log.
pub struct Event<'a> {
    pub kind: &'a str,
    pub data: &'a Value,
    /// Whether it took the place of earlier messages.
    pub replaces: bool,
    /// The message it added, if it added one.
    pub message: Option<Value>,
}

impl State {
    /// Finish an answer's text, with the turn's pictures linked to it.
    fn complete_text(&mut self, id: &str, turn: &str, item: &str) {
        let Some(running) = self.turn(id, turn) else { return };
        running.turn.link_pictures();
        let value = running.turn.items.iter().find(|held| held.id() == item).map(|held| held.value.clone());
        if let Some(value) = value {
            self.item(id, turn, "completed", &value);
        }
    }
}

impl Bridge {
    /// Show a committed entry. Called in log order, before the agent is idle.
    pub fn on_event(&self, id: &str, event: Event) {
        self.voice_hears(id, &event);
        let mut state = self.state();
        if event.kind == "session/title"
            && let Some(title) = event.data["title"].as_str()
        {
            state.emit(id, "thread/name/updated", json!({ "threadId": id, "threadName": title }));
        }
        let Some(running) = state.running.get_mut(id) else { return };
        let turn = running.turn.id.clone();
        if event.replaces || event.kind == "compaction/end" {
            running.replaced += 1;
        }
        match event.kind {
            "user/message" => {
                let message = event.message.unwrap_or_else(|| with(json!({ "role": "user" }), event.data.clone()));
                state.reconcile(id, &message);
            }
            "turn/end" => running.ended = Some(event.data["reason"].clone()),
            "working-directory/change" => running.cwd = event.data["cwd"].as_str().map(str::to_owned),
            "compaction/start" => {
                let item = json!({ "type": "contextCompaction", "id": new_id() });
                running.compaction = item["id"].as_str().map(str::to_owned);
                running.turn.items.push(Item::new(item.clone()));
                state.item(id, &turn, "started", &item);
            }
            "compaction/end" => {
                if let Some(held) = running.compaction.take() {
                    state.item(id, &turn, "completed", &json!({ "type": "contextCompaction", "id": held }));
                }
            }
            "tool/result" => {
                if let Some(message) = event.message {
                    self.tool_result(&mut state, id, &turn, message);
                }
            }
            "assistant/message" => {
                if let Some(message) = event.message.filter(|message| message["role"] == "assistant") {
                    self.assistant_message(&mut state, id, &turn, message);
                }
            }
            _ => {}
        }
    }
    fn tool_result(&self, state: &mut State, id: &str, turn: &str, message: Value) {
        let Some(running) = state.turn(id, turn) else { return };
        let call = message["toolCallId"].as_str().unwrap_or("").to_owned();
        if !running.turn.items.iter().any(|item| item.id() == call && !item.is("agentMessage")) {
            return;
        }
        let result = running.results.entry(call.clone()).or_default();
        *result += 1;
        if images(&message).next().is_none() {
            return finish_call(state, id, turn, &call, &message, &Pictures::default());
        }
        // The pictures a tool returned are read first, so the phone can show
        // them. A newer result, or a replaced history, makes this one stale.
        let (bridge, result, replaced, stop) = (self.clone(), *result, running.replaced, running.stop.clone());
        let (id, turn) = (id.to_owned(), turn.to_owned());
        running.pictures.push(job(async move {
            let messages = [message];
            let pictures = bridge.pictures(&id, &messages, &stop).await;
            let mut state = bridge.state();
            let Some(running) = state.turn(&id, &turn) else { return };
            if !stop.is_cancelled() && running.replaced == replaced && running.results.get(&call) == Some(&result) {
                finish_call(&mut state, &id, &turn, &call, &messages[0], &pictures);
            }
        }));
    }
    fn assistant_message(&self, state: &mut State, id: &str, turn: &str, message: Value) {
        let Some(running) = state.turn(id, turn) else { return };
        let blocks = || message["content"].as_array().into_iter().flatten().filter(|block| block["type"] == "tool-call");
        let calls: Vec<&str> = blocks().filter_map(|block| block["id"].as_str()).collect();
        let turns = project(std::slice::from_ref(&message), None, &Pictures::default(), running.cwd.as_deref(), false);
        let mut writing = running.writing.take();
        // An answer waits for the pictures it will link to.
        let waits: Vec<Job> = if calls.is_empty() { running.pictures.clone() } else { vec![] };
        // DSH's task list is the phone's plan.
        for block in blocks().filter(|block| block["name"] == "todo_write") {
            let args = arguments(&block["arguments"]);
            let Some(todos) = args["todos"].as_array() else { continue };
            let plan = todos.iter().filter(|todo| todo["content"].is_string()).map(|todo| {
                let status = match todo["status"].as_str() {
                    Some("in_progress") => "inProgress",
                    Some("completed") => "completed",
                    _ => "pending",
                };
                json!({ "step": todo["content"], "status": status })
            });
            let plan = json!({ "threadId": id, "turnId": turn, "explanation": null, "plan": plan.collect::<Vec<_>>() });
            state.emit(id, "turn/plan/updated", plan);
        }
        for item in turns.into_iter().flat_map(|turn| turn.items) {
            let text = item.is("agentMessage");
            let name = match writing.take_if(|_| text) {
                // The text is on the phone already: that item is finished
                // instead of showing the reply twice.
                Some(shown) => {
                    state.shown.set(shown_key(id, item.id()), shown.id.clone());
                    let held = state.turn(id, turn).and_then(|running| {
                        running.turn.items.iter_mut().find(|held| held.id() == shown.id)
                    });
                    if let Some(held) = held {
                        held.value["text"] = item.value["text"].clone();
                    }
                    shown.id
                }
                None => {
                    let name = item.id().to_owned();
                    state.item(id, turn, "started", &item.value);
                    if !text && !calls.contains(&name.as_str()) {
                        state.item(id, turn, "completed", &item.value);
                    }
                    if let Some(running) = state.turn(id, turn) {
                        running.turn.items.push(item);
                    }
                    name
                }
            };
            if !text {
                continue;
            }
            if waits.is_empty() {
                state.complete_text(id, turn, &name);
            } else if let Some(running) = state.turn(id, turn) {
                let (bridge, waits) = (self.clone(), waits.clone());
                let (id, turn) = (id.to_owned(), turn.to_owned());
                running.pictures.push(job(async move {
                    futures::future::join_all(waits).await;
                    bridge.state().complete_text(&id, &turn, &name);
                }));
            }
        }
    }
    /// Show text as the model writes it. The message it becomes completes the
    /// same item.
    pub fn on_stream(&self, id: &str, frame: &Value) {
        let mut state = self.state();
        let Some(running) = state.running.get_mut(id) else { return };
        let turn = running.turn.id.clone();
        match frame["type"].as_str() {
            Some("start") => running.writing = None,
            Some("end") => {
                // An attempt that came to nothing must not stay open.
                if frame["outcome"]["eventType"] != "assistant/message"
                    && let Some(Writing { id: name, text }) = running.writing.take()
                {
                    let held = running.turn.items.iter_mut().find(|item| item.id() == name);
                    held.into_iter().for_each(|item| item.value["text"] = json!(text));
                    state.item(id, &turn, "completed", &Item::message(&name, &text).value);
                }
            }
            _ => {
                let chunk = &frame["chunk"];
                let Some(text) = chunk["text"].as_str().filter(|text| chunk["type"] == "text-delta" && !text.is_empty()) else {
                    return;
                };
                let new = running.writing.is_none();
                let writing = running.writing.get_or_insert_with(|| Writing { id: new_id(), text: String::new() });
                writing.text.push_str(text);
                let name = writing.id.clone();
                if new {
                    let item = Item::message(&name, "");
                    running.turn.items.push(item.clone());
                    state.item(id, &turn, "started", &item.value);
                }
                let delta = json!({ "threadId": id, "turnId": turn, "itemId": name, "delta": text });
                state.emit(id, "item/agentMessage/delta", delta);
            }
        }
    }

    /// Ask the phone that drives the turn. One that drops is asked again when
    /// it is back in time; `None` leaves the question to DSH's own windows.
    async fn ask(&self, id: &str, method: &str, params: Value, flag: &str, stop: &CancellationToken) -> Option<Value> {
        // The phone's list shows that the conversation waits for the person.
        self.state().status(id, Some(&[flag]));
        let answer = self.ask_driver(id, method, params, stop).await;
        let state = self.state();
        if state.running.contains_key(id) {
            state.status(id, Some(&[]));
        }
        answer
    }
    async fn ask_driver(&self, id: &str, method: &str, params: Value, stop: &CancellationToken) -> Option<Value> {
        loop {
            let (_, phone) = self.state().driver(id)?;
            if let Ok(answer) = phone.ask(method, params.clone(), stop).await {
                return Some(answer);
            }
            let again = self.state().driver(id);
            // A phone that is still there turned the question down itself.
            if stop.is_cancelled() || again.is_some_and(|(_, held)| held == phone) || !self.phone_returns(id, stop).await {
                return None;
            }
        }
    }
    async fn phone_returns(&self, id: &str, stop: &CancellationToken) -> bool {
        let ends = Instant::now() + PHONE_RETURNS;
        loop {
            let arrived = self.arrived.notified();
            {
                let state = self.state();
                if !state.running.contains_key(id) {
                    return false;
                }
                if state.driver(id).is_some() {
                    return true;
                }
            }
            tokio::select! {
                _ = stop.cancelled() => return false,
                _ = tokio::time::sleep_until(ends) => return false,
                _ = arrived => {}
            }
        }
    }

    /// DSH's questions to the person, answered as DSH's own form answers them.
    /// A call asks aloud what it can.
    pub async fn on_question(&self, id: &str, request: &Value, stop: &CancellationToken) -> Option<Value> {
        if let Ok(answer) = self.ask_aloud(id, request).await {
            return answer;
        }
        let (turn, _) = self.state().driver(id)?;
        let questions = request["questions"].as_array()?;
        let shown = questions.iter().map(|question| {
            let text = question["question"].as_str().unwrap_or("");
            let detail = question["detail"].as_str().filter(|detail| !detail.is_empty());
            let options = question["options"].as_array().filter(|options| !options.is_empty()).map(|options| {
                let options = options.iter();
                options.map(|o| json!({ "label": o["label"], "description": o["description"].as_str().unwrap_or("") })).collect::<Vec<_>>()
            });
            json!({
                "id": question["id"], "header": question["header"].as_str().unwrap_or(""), "isOther": true, "isSecret": false,
                "question": detail.map_or_else(|| text.to_owned(), |detail| format!("{text}\n\n{detail}")), "options": options,
            })
        });
        let params = json!({
            "threadId": id, "turnId": turn, "isBlocking": true, "questions": shown.collect::<Vec<_>>(),
            "itemId": request["wait"]["callId"].as_str().map_or_else(new_id, str::to_owned),
        });
        let answer = self.ask(id, "item/tool/requestUserInput", params, "waitingOnUserInput", stop).await?;
        let answers = questions.iter().map(|question| {
            let given = &answer["answers"][question["id"].as_str().unwrap_or("")]["answers"];
            let given = given.as_array().into_iter().flatten().filter_map(Value::as_str);
            let label = |text: &str| question["options"].as_array().is_some_and(|all| all.iter().any(|o| o["label"] == text));
            let (selected, custom): (Vec<&str>, Vec<&str>) = given.partition(|text| label(text));
            let mut value = json!({ "id": question["id"], "selected": selected });
            if custom.iter().any(|text| !text.is_empty()) {
                value["custom"] = json!(custom.join("\n"));
            }
            value
        });
        Some(json!({ "answers": answers.collect::<Vec<_>>() }))
    }
    /// The phone's answer to an approval, as DSH names its outcomes.
    pub async fn on_approval(&self, id: &str, request: &Value, stop: &CancellationToken) -> Option<&'static str> {
        let (turn, _) = self.state().driver(id)?;
        let call = request["callId"].as_str();
        let read = self.dsh.read(id).await.ok();
        let found = read.iter().flat_map(|read| read.messages.iter().rev()).filter(|m| m["role"] == "assistant");
        let found = found.flat_map(|message| message["content"].as_array().into_iter().flatten());
        let found = found.filter(|block| block["type"] == "tool-call").find(|block| call.is_some() && block["id"].as_str() == call);
        let reason = [&request["displayReason"]["en"], &request["reason"]].into_iter().find_map(|text| text.as_str());
        let mut params = json!({
            "threadId": id, "turnId": turn, "itemId": call.map_or_else(new_id, str::to_owned), "reason": reason,
            "startedAtMs": chrono::Utc::now().timestamp_millis(),
        });
        // An edit is shown with the phone's own view of the change, which the
        // call already created; anything else as a command.
        let edit = found.is_some_and(|block| block["name"] == "edit" || block["name"] == "write");
        let method = if edit {
            params["grantRoot"] = Value::Null;
            "item/fileChange/requestApproval"
        } else {
            let args = found.map(|block| arguments(&block["arguments"]));
            let command = args.as_ref().and_then(|args| args["command"].as_str().or(args["cmd"].as_str()).map(str::to_owned));
            let command = command.unwrap_or_else(|| match (found, args) {
                (Some(block), Some(args)) => format!("{} {args}", block["name"].as_str().unwrap_or("")),
                _ => request["toolName"].as_str().unwrap_or("").into(),
            });
            let more = json!({
                "command": clip(&command, 2000), "cwd": read.as_ref().and_then(|read| read.cwd.as_ref()), "commandActions": [],
                "availableDecisions": ["accept", "decline", "cancel"],
            });
            params = with(params, more);
            "item/commandExecution/requestApproval"
        };
        let answer = self.ask(id, method, params, "waitingOnApproval", stop).await?;
        log("approval answered", json!({ "threadId": id, "turnId": turn }));
        Some(match answer["decision"].as_str() {
            // DSH keeps no approvals for a whole session, so neither does this.
            Some("accept" | "acceptForSession") => "allowed-once",
            Some("cancel") => "cancelled",
            _ => "rejected",
        })
    }
}
fn finish_call(state: &mut State, id: &str, turn: &str, call: &str, message: &Value, pictures: &Pictures) {
    let Some(running) = state.turn(id, turn) else { return };
    let Some(item) = running.turn.items.iter_mut().find(|item| item.id() == call && !item.is("agentMessage")) else { return };
    finish_tool(item, message, pictures);
    let value = item.value.clone();
    state.item(id, turn, "completed", &value);
}
