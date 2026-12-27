//! A phone's message becoming a turn: sent now, queued, added to the running
//! turn, or stopped. At most one turn per conversation is on its way.
use super::*;
use crate::{
    catalog::mode_of,
    rpc::{clip, log, warn},
    turns::{IMAGES, Item, Turn, data_image, new_id, seconds},
};
use base64::{Engine, engine::general_purpose::STANDARD};

const ADMISSION: Duration = Duration::from_secs(30);
const REFUSED: &str = "DSH did not accept the message";

/// A phone's message, as it shows it and as DSH takes it.
pub(super) struct Input {
    text: String,
    pictures: Vec<Value>,
    content: Vec<Value>,
}
fn skill(name: &str) -> bool {
    !name.is_empty()
        && name.split('-').all(|part| {
            !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}
fn cancelled() -> Fault {
    Fault::rpc(crate::rpc::CANCELLED, "Turn start cancelled")
}
fn turn_error(message: &str) -> Value {
    json!({ "message": message, "codexErrorInfo": null, "additionalDetails": null })
}
fn queued_id(entry: &Value) -> &str {
    entry["id"].as_str().unwrap_or("")
}

impl Bridge {
    /// The phone's input with its uploaded pictures in place of their paths.
    fn resolve(&self, input: &Value, phone: Option<&Phone>) -> Result<Vec<Value>, Fault> {
        let parts = input.as_array().into_iter().flatten().map(|part| {
            let staged = part["type"] == "localImage";
            if staged { self.uploads.image(phone.and_then(Phone::client), &part["path"]) } else { Ok(part.clone()) }
        });
        parts.collect()
    }
    pub(super) fn input(&self, input: &Value, phone: Option<&Phone>) -> Result<Input, Fault> {
        let parts = self.resolve(input, phone)?;
        let of = |kind: &'static str| parts.iter().filter(move |part| part["type"] == kind);
        // A picked skill is written the way DSH invokes one, ahead of the text.
        let skills = of("skill").filter_map(|part| part["name"].as_str()).filter(|name| skill(name));
        let mut words: Vec<String> = skills.map(|name| format!("/{name}")).collect();
        let text: Vec<&str> = of("text").filter_map(|part| part["text"].as_str()).filter(|text| !text.is_empty()).collect();
        if !text.is_empty() {
            words.push(text.join("\n"));
        }
        let text = words.join(" ");
        let pictures: Vec<Value> = of("image").filter(|part| part["url"].is_string()).cloned().collect();
        if text.is_empty() && pictures.is_empty() {
            return Err(Fault::invalid("Send some text or an image"));
        }
        if pictures.len() > IMAGES {
            return Err(Fault::invalid(format!("At most {IMAGES} images per message")));
        }
        let mut content: Vec<Value> = (!text.is_empty()).then(|| json!({ "type": "text", "text": text })).into_iter().collect();
        for picture in &pictures {
            let (media, data) = data_image(picture["url"].as_str().unwrap_or(""))
                .ok_or_else(|| Fault::invalid("Only images sent inline are supported"))?;
            content.push(json!({ "type": "image", "data": STANDARD.encode(data), "mediaType": media, "name": "phone-image" }));
        }
        Ok(Input { text, pictures, content })
    }

    /// Start a turn with a phone's message.
    pub(super) async fn start_turn(&self, params: &Value, phone: Option<&Phone>, queued: Option<Value>) -> Result<Value, Fault> {
        let id = thread_id(params)?;
        let launch = {
            let mut state = self.state();
            if state.closed {
                return Err(cancelled());
            }
            if state.busy(id) {
                return Err(Fault::invalid(BUSY));
            }
            state.launches += 1;
            let launch =
                Launch { number: state.launches, queued, submitted: false, stop: CancellationToken::new() };
            state.starting.insert(id.into(), launch.clone());
            launch
        };
        let result = self.admit(id, params, phone, &launch).await;
        self.release(id, &launch);
        result
    }
    fn release(&self, id: &str, launch: &Launch) {
        let mut state = self.state();
        if state.starting.get(id).is_some_and(|held| held.number == launch.number) {
            state.starting.remove(id);
        }
    }
    async fn admit(&self, id: &str, params: &Value, phone: Option<&Phone>, launch: &Launch) -> Result<Value, Fault> {
        let Input { text, pictures, content } = self.input(&params["input"], phone)?;
        let going = || if launch.stop.is_cancelled() || self.state().closed { Err(cancelled()) } else { Ok(()) };
        self.state().last_prompt.clone_from(&text);
        self.dsh.open(id).await?;
        let conversation = self.dsh.read(id).await?;
        going()?;
        self.subscribe(id, phone);
        self.catalog.apply(id, conversation.model.as_ref(), params).await?;
        going()?;
        self.apply_permission(id, params);
        // A speed for this turn alone leaves the conversation's own untouched.
        let once = params.get("serviceTierForTurn").filter(|tier| tier.is_string());
        if once.is_none() {
            self.apply_speed(id, params).await?;
        }
        going()?;
        let turn = Turn::begin();
        let turn_id = turn.id.clone();
        let text = (!text.is_empty()).then(|| json!({ "type": "text", "text": text, "text_elements": [] }));
        let shown = pictures.iter().map(|picture| json!({ "type": "image", "url": picture["url"] }));
        let user = json!({
            "type": "userMessage", "id": new_id(), "clientId": params["clientUserMessageId"],
            "content": text.into_iter().chain(shown).collect::<Vec<_>>(),
        });
        {
            let mut state = self.state();
            if state.running.contains_key(id) {
                return Err(Fault::invalid(BUSY));
            }
            if let Some(entry) = &launch.queued
                && !state.queues.get(id).is_some_and(|queue| queue.iter().any(|held| queued_id(held) == queued_id(entry)))
            {
                return Err(Fault::invalid("Queued submission was deleted before starting"));
            }
            let started = turn.full();
            let mut running = Running::new(turn, launch.stop.clone());
            running.turn.items.push(Item::new(user.clone()));
            running.prior = conversation.messages.iter().filter_map(|m| m["id"].as_str().map(str::to_owned)).collect();
            running.cwd.clone_from(&conversation.cwd);
            running.queued.clone_from(&launch.queued);
            running.user = Some(user.clone());
            running.speed = once.and_then(mode_of).and_then(|mode| self.dsh.hold_speed(id, mode));
            state.running.insert(id.into(), running);
            if let Some(launch) = state.starting.get_mut(id) {
                launch.submitted = true;
            }
            state.emit(id, "turn/started", json!({ "threadId": id, "turn": started }));
            state.status(id, Some(&[]));
            state.item(id, &turn_id, "started", &user);
            state.item(id, &turn_id, "completed", &user);
        }
        log("turn accepted", json!({ "threadId": id, "turnId": turn_id, "images": pictures.len() }));
        let request = match &launch.queued {
            Some(entry) => json!(queued_id(entry)),
            None => json!(new_id()),
        };
        if let Err(error) = self.submit(id, request, "queue", content, &launch.stop).await {
            let mut state = self.state();
            let held = state.turn(id, &turn_id).is_some().then(|| state.running.remove(id)).flatten();
            let stopped = state.closed || held.is_none() || launch.stop.is_cancelled();
            if let Some(mut held) = held {
                held.turn.status = if stopped { "interrupted" } else { "failed" };
                held.turn.completed = Some(seconds(None));
                held.turn.error = if stopped { Value::Null } else { turn_error(REFUSED) };
                state.emit(id, "turn/completed", json!({ "threadId": id, "turn": held.turn.full() }));
                state.status(id, None);
            }
            let why = clip(error.message(), 200);
            return Err(if stopped { cancelled() } else { Fault::internal(format!("{REFUSED}: {why}")) });
        }
        if let Some(entry) = &launch.queued {
            let mut state = self.state();
            if let Some(queue) = state.queues.get_mut(id) {
                queue.retain(|held| queued_id(held) != queued_id(entry));
            }
            state.emit(id, "thread/queue/changed", json!({ "threadId": id }));
        }
        // It was stopped while DSH was still taking it in.
        if launch.stop.is_cancelled() {
            if let Some(running) = self.state().turn(id, &turn_id) {
                running.ended.get_or_insert_with(|| json!({ "kind": "aborted" }));
            }
            let _ = self.dsh.call("session/cancel", json!({ "sessionId": id })).await;
        }
        self.release(id, launch);
        let (bridge, thread, turn, phone) = (self.clone(), id.to_owned(), turn_id.clone(), phone.cloned());
        tokio::spawn(async move { bridge.finish(thread, turn, phone).await });
        // The message itself arrives as an item, matched by the phone's own id.
        let answer = self.state().turn(id, &turn_id).map(|running| Turn { items: vec![], ..running.turn.clone() });
        Ok(json!({ "turn": answer.unwrap_or_else(|| Turn::new(turn_id, seconds(None))).full() }))
    }
    /// Hand a message to DSH. One that is stopped or takes too long is not
    /// waited for, and whatever it starts afterwards is cancelled.
    async fn submit(&self, id: &str, request: Value, mode: &str, content: Vec<Value>, stop: &CancellationToken) -> Result<(), Fault> {
        let request = json!({ "requestId": request, "sessionId": id, "mode": mode, "content": content });
        let (bridge, thread) = (self.clone(), id.to_owned());
        let abandoned = CancellationToken::new();
        let watched = abandoned.clone();
        let work = tokio::spawn(async move {
            let admitted = bridge.dsh.call("session/prompt", request).await;
            if watched.is_cancelled() && admitted.is_ok() && !bridge.state().busy(&thread) {
                let _ = bridge.dsh.call("session/cancel", json!({ "sessionId": thread })).await;
            }
            admitted
        });
        let admitted = tokio::select! {
            biased;
            admitted = work => admitted.map_err(|_| Fault::internal(REFUSED))?,
            _ = stop.cancelled() => Err(cancelled()),
            _ = tokio::time::sleep(ADMISSION) => Err(Fault::internal("DSH took too long")),
        };
        match admitted {
            Ok(answer) if answer["accepted"] == false => Err(Fault::internal("DSH rejected the message")),
            Ok(_) => Ok(()),
            Err(error) => {
                abandoned.cancel();
                Err(error)
            }
        }
    }

    /// Close a turn once DSH has stopped working on it.
    async fn finish(&self, id: String, turn_id: String, phone: Option<Phone>) {
        let id = id.as_str();
        self.dsh.idle(id).await;
        let steers = match self.state().turn(id, &turn_id) {
            Some(running) => {
                running.finishing = true;
                std::mem::take(&mut running.steers)
            }
            None => return,
        };
        if !steers.is_empty() {
            futures::future::join_all(steers).await;
            // A late addition can have started the agent once more.
            self.dsh.idle(id).await;
        }
        loop {
            let pictures = match self.state().turn(id, &turn_id) {
                Some(running) => {
                    running.speed = None;
                    std::mem::take(&mut running.pictures)
                }
                None => return,
            };
            if pictures.is_empty() {
                break;
            }
            futures::future::join_all(pictures).await;
        }
        let read = self.dsh.read(id).await;
        let usage = self.token_usage(id).await;
        {
            let mut state = self.state();
            if state.turn(id, &turn_id).is_none() {
                return;
            }
            for message in read.iter().flat_map(|read| &read.messages) {
                state.reconcile(id, message);
            }
            let Some(mut running) = state.running.remove(id) else { return };
            running.turn.link_pictures();
            let reason = running.ended.take().unwrap_or(Value::Null);
            running.turn.status = match reason["kind"].as_str() {
                Some("error") => "failed",
                Some("aborted" | "interrupted") => "interrupted",
                _ => "completed",
            };
            if reason["kind"] == "error" {
                let error = &reason["error"];
                let text = error["message"].as_str().or(error["code"].as_str()).unwrap_or("The model request failed");
                running.turn.error = turn_error(clip(text, 500));
                let failed = json!({ "threadId": id, "turnId": turn_id, "willRetry": false, "error": running.turn.error });
                state.emit(id, "error", failed);
            }
            self.close_turn(&state, id, &mut running, usage);
        }
        self.next_queued(id, phone);
    }
    fn close_turn(&self, state: &State, id: &str, running: &mut Running, usage: Option<Value>) {
        running.turn.completed = Some(seconds(None));
        running.stop.cancel();
        if let Some(usage) = usage {
            let usage = json!({ "threadId": id, "turnId": running.turn.id, "tokenUsage": usage });
            state.emit(id, "thread/tokenUsage/updated", usage);
        }
        state.emit(id, "turn/completed", json!({ "threadId": id, "turn": running.turn.full() }));
        state.status(id, None);
        log("turn completed", json!({ "threadId": id, "turnId": running.turn.id, "status": running.turn.status }));
    }
    fn next_queued(&self, id: &str, phone: Option<Phone>) {
        let waits = {
            let state = self.state();
            !state.closed && state.queues.get(id).is_some_and(|queue| !queue.is_empty())
        };
        if waits {
            let (bridge, id) = (self.clone(), id.to_owned());
            let start: BoxFuture<'static, ()> = Box::pin(async move {
                if let Err(error) = bridge.start_queued(&id, phone.as_ref(), None, &Value::Null).await {
                    warn("queued turn not accepted", json!({ "threadId": id, "code": error.code() }));
                }
            });
            tokio::spawn(start);
        }
    }

    pub(super) async fn start_queued(&self, id: &str, phone: Option<&Phone>, wanted: Option<&str>, picks: &Value) -> Result<Value, Fault> {
        let found = self.state().queues.get(id).and_then(|queue| {
            queue.iter().find(|entry| wanted.is_none_or(|wanted| queued_id(entry) == wanted)).cloned()
        });
        let queued = found.ok_or_else(|| Fault::invalid("Nothing queued"))?;
        let params = json!({
            "threadId": id, "input": queued["input"], "clientUserMessageId": queued["clientUserMessageId"],
            "model": picks["model"], "effort": picks["effort"],
        });
        self.start_turn(&params, phone, Some(queued)).await
    }
    pub(super) async fn queue(&self, params: &Value, phone: &Phone) -> Result<Value, Fault> {
        if !params["input"].is_array() {
            return Err(Fault::invalid("input is required"));
        }
        let id = thread_id(params)?;
        let submission = params["clientUserMessageId"].as_str().map_or_else(new_id, str::to_owned);
        let existing = {
            let state = self.state();
            let waiting = state.queues.get(id).into_iter().flatten();
            let sent = state.running.get(id).and_then(|running| running.queued.as_ref());
            waiting.chain(sent).find(|entry| entry["clientUserMessageId"] == submission).cloned()
        };
        if let Some(existing) = existing {
            self.subscribe(id, Some(phone));
            return Ok(json!({ "queuedSubmission": existing }));
        }
        // The picture itself is kept: an upload's path runs out.
        let input = json!(self.resolve(&params["input"], Some(phone))?);
        self.input(&input, Some(phone))?;
        let entry = json!({ "id": new_id(), "clientUserMessageId": submission, "input": input });
        self.subscribe(id, Some(phone));
        let free = {
            let mut state = self.state();
            state.queues.entry(id.into()).or_default().push(entry.clone());
            state.emit(id, "thread/queue/changed", json!({ "threadId": id }));
            !state.busy(id)
        };
        if free {
            self.start_queued(id, Some(phone), Some(queued_id(&entry)), params).await?;
        }
        Ok(json!({ "queuedSubmission": entry }))
    }
    pub(super) fn unqueue(&self, params: &Value) -> Result<Value, Fault> {
        let (id, wanted) = (thread_id(params)?, &params["queuedSubmissionId"]);
        let mut state = self.state();
        let sending = state.starting.get(id).filter(|launch| launch.submitted).and_then(|launch| launch.queued.as_ref());
        if sending.is_some_and(|entry| entry["id"] == *wanted) {
            return Err(Fault::invalid("Queued submission is being accepted"));
        }
        let queue = state.queues.entry(id.into()).or_default();
        let before = queue.len();
        queue.retain(|entry| entry["id"] != *wanted);
        let deleted = queue.len() != before;
        if deleted {
            state.emit(id, "thread/queue/changed", json!({ "threadId": id }));
        }
        Ok(json!({ "deleted": deleted }))
    }
    pub(super) fn reorder(&self, params: &Value) -> Result<Value, Fault> {
        let id = thread_id(params)?;
        let order: Vec<&str> = params["queuedSubmissionIds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let mut state = self.state();
        let queue = state.queues.entry(id.into()).or_default();
        // The sort is stable: what the phone does not name follows as it was.
        queue.sort_by_key(|entry| order.iter().position(|id| *id == queued_id(entry)).unwrap_or(order.len()));
        state.emit(id, "thread/queue/changed", json!({ "threadId": id }));
        Ok(json!({}))
    }

    /// Add a message to the turn the phone expects to be running.
    pub(super) async fn steer(&self, params: &Value, phone: &Phone) -> Result<Value, Fault> {
        let id = thread_id(params)?;
        let wanted = params["expectedTurnId"].as_str().unwrap_or("").to_owned();
        let current = |state: &mut State| {
            let starting = state.starting.contains_key(id);
            state.turn(id, &wanted).filter(|running| running.accepts_more() && !starting).map(|running| running.stop.clone())
        };
        let inactive = || Fault::invalid("The expected turn is not active");
        current(&mut self.state()).ok_or_else(inactive)?;
        let content = self.input(&params["input"], Some(phone))?.content;
        let (tell, told) = tokio::sync::oneshot::channel();
        {
            let mut state = self.state();
            let stop = current(&mut state).ok_or_else(inactive)?;
            let (bridge, thread, turn) = (self.clone(), id.to_owned(), wanted.clone());
            // The turn stays open until DSH has taken this in, so that a late
            // one never starts work after its turn has ended.
            let adding = job(async move {
                let result = bridge.submit(&thread, json!(new_id()), "steer", content, &stop).await;
                if result.is_ok() {
                    let ended = {
                        let mut state = bridge.state();
                        state.turn(&thread, &turn).is_some_and(|running| !running.accepts_more())
                    };
                    if ended {
                        let _ = bridge.dsh.call("session/cancel", json!({ "sessionId": thread })).await;
                    }
                }
                let _ = tell.send(result);
            });
            if let Some(running) = state.turn(id, &wanted) {
                running.steers.push(adding);
            }
        }
        told.await.map_err(|_| inactive())??;
        Ok(json!({ "turnId": wanted }))
    }
    pub(super) async fn interrupt(&self, params: &Value) -> Result<Value, Fault> {
        let id = thread_id(params)?;
        let running = {
            let mut state = self.state();
            let wanted = &params["turnId"];
            let launch = state.starting.get(id).map(|launch| launch.stop.clone());
            match state.running.get_mut(id) {
                // A repeated request can arrive after the next turn has begun.
                Some(running) if !wanted.is_null() && *wanted != running.turn.id => return Ok(json!({})),
                None if !wanted.is_null() => return Ok(json!({})),
                Some(running) if running.finishing || running.ended.is_some() || running.stop.is_cancelled() => {
                    return Ok(json!({}));
                }
                Some(running) => {
                    running.speed = None;
                    running.stop.cancel();
                    true
                }
                None => {
                    launch.inspect(CancellationToken::cancel);
                    false
                }
            }
        };
        if running {
            let _ = self.dsh.call("session/cancel", json!({ "sessionId": id })).await;
        }
        Ok(json!({}))
    }

    /// Condense the older history, shown as a turn of its own.
    pub(super) async fn compact(&self, params: &Value, phone: &Phone) -> Result<Value, Fault> {
        let id = thread_id(params)?;
        self.dsh.open(id).await?;
        let (stop, turn) = (CancellationToken::new(), Turn::begin());
        let turn_id = turn.id.clone();
        {
            let mut state = self.state();
            if state.busy(id) {
                return Err(Fault::invalid(BUSY));
            }
            state.watch(id, phone);
            let started = json!({ "threadId": id, "turn": turn.full() });
            state.running.insert(id.into(), Running::new(turn, stop.clone()));
            state.emit(id, "turn/started", started);
            state.status(id, Some(&[]));
        }
        let (bridge, id) = (self.clone(), id.to_owned());
        tokio::spawn(async move {
            let result = bridge.dsh.compact(&id, &stop).await;
            let result = result.unwrap_or_else(|| Err(Fault::internal("This conversation cannot be compacted")));
            bridge.dsh.idle(&id).await;
            let usage = bridge.token_usage(&id).await;
            let mut state = bridge.state();
            if state.turn(&id, &turn_id).is_none() {
                return;
            }
            let Some(mut running) = state.running.remove(&id) else { return };
            running.turn.status = match &result {
                _ if stop.is_cancelled() => "interrupted",
                Ok(_) => "completed",
                Err(_) => "failed",
            };
            match result {
                Ok(true) if running.turn.status == "completed" && running.turn.items.is_empty() => {
                    let item = json!({ "type": "contextCompaction", "id": new_id() });
                    state.item(&id, &turn_id, "started", &item);
                    state.item(&id, &turn_id, "completed", &item);
                    running.turn.items.push(Item::new(item));
                }
                Err(error) if running.turn.status == "failed" => {
                    running.turn.error = turn_error(clip(error.message(), 500));
                    let failed = json!({ "threadId": id, "turnId": turn_id, "willRetry": false, "error": running.turn.error });
                    state.emit(&id, "error", failed);
                }
                _ => {}
            }
            bridge.close_turn(&state, &id, &mut running, usage);
            drop(state);
            bridge.next_queued(&id, None);
        });
        Ok(json!({}))
    }

    pub(super) fn apply_permission(&self, id: &str, params: &Value) {
        if let Some(preset) = crate::config::permission_preset(params)
            && self.dsh.permission(id).as_deref() != Some(preset)
        {
            self.dsh.set_permission(id, preset);
        }
    }
    pub(super) async fn apply_speed(&self, id: &str, params: &Value) -> Result<(), Fault> {
        match params.get("serviceTier").and_then(mode_of) {
            Some(mode) if self.dsh.speed(id).as_deref() != Some(mode) => self.dsh.set_speed(id, mode).await,
            _ => Ok(()),
        }
    }

    /// The phone asks its host to name a new chat in a conversation of its own.
    /// The name is the start of what was just sent; no model is asked.
    pub(super) fn title_thread(&self) -> Value {
        let id = format!("ephemeral-{}", new_id());
        let mut state = self.state();
        state.titles.retain(|_, at| at.elapsed() < ADOPT);
        state.titles.insert(id.clone(), Instant::now());
        drop(state);
        let thread = crate::turns::Thread { id, ..Default::default() }.json();
        with(self.settings(None, None), json!({ "thread": with(thread, json!({ "ephemeral": true })) }))
    }
    pub(super) fn title_turn(&self, params: &Value, phone: &Phone) -> Value {
        let id = params["threadId"].as_str().unwrap_or("");
        let source = {
            let mut state = self.state();
            state.titles.remove(id);
            state.last_prompt.clone()
        };
        let asked = params["input"].as_array().into_iter().flatten().filter_map(|part| part["text"].as_str());
        let asked = asked.collect::<Vec<_>>().join("\n");
        let source = Some(source).filter(|text| !text.is_empty()).or_else(|| {
            asked.split("\n\n").map(str::trim).filter(|part| !part.is_empty()).last().map(str::to_owned)
        });
        let source = source.unwrap_or_else(|| "DSH".into());
        let title = clip(source.lines().next().unwrap_or("").trim(), 36);
        let mut turn = Turn::begin();
        let started = turn.full();
        let item = Item::message(&new_id(), title);
        phone.notify("turn/started", json!({ "threadId": id, "turn": started }));
        let now = chrono::Utc::now().timestamp_millis();
        phone.notify("item/completed", json!({ "threadId": id, "turnId": turn.id, "item": item.value, "completedAtMs": now }));
        turn.items.push(item);
        (turn.status, turn.completed) = ("completed", Some(seconds(None)));
        phone.notify("turn/completed", json!({ "threadId": id, "turn": turn.full() }));
        json!({ "turn": started })
    }
}
