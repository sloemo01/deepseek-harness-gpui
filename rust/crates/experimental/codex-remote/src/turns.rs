//! A DSH conversation as the phone shows it: turns of items, where a shell
//! command, a file edit, a search or a picture has a view of its own.
use crate::rpc::clip;
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::Utc;
use serde_json::{Value, json};
use std::collections::HashMap;
use uuid::Uuid;

/// Pictures the phone gets with one conversation or message.
pub const IMAGES: usize = 8;

/// A picture the account holds for the phone.
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub file: String,
    pub url: String,
}
/// What the phone can show for each attachment: the picture itself as a data
/// URL, and where the account has it.
#[derive(Clone, Default)]
pub struct Pictures {
    pub urls: HashMap<String, String>,
    pub assets: HashMap<String, Asset>,
}
impl Pictures {
    fn shown(&self, block: &Value) -> Option<&str> {
        let id = attachment(block)?;
        self.assets.get(id).map(|asset| asset.url.as_str()).or_else(|| self.urls.get(id).map(String::as_str))
    }
}

#[derive(Clone, Debug)]
struct Output {
    asset: Option<Asset>,
    state: Option<Value>,
}
#[derive(Clone, Debug)]
pub struct Item {
    pub value: Value,
    output: Option<Output>,
    /// The picture links this text already carries, by file.
    linked: Vec<(String, String)>,
}
impl Item {
    pub fn new(value: Value) -> Self {
        Self { value, output: None, linked: vec![] }
    }
    pub fn id(&self) -> &str {
        self.value["id"].as_str().unwrap_or("")
    }
    pub fn is(&self, kind: &str) -> bool {
        self.value["type"] == kind
    }
    pub fn message(id: &str, text: &str) -> Self {
        Self::new(json!({ "type": "agentMessage", "id": id, "text": text, "phase": null, "memoryCitation": null, "delivery": null }))
    }
}

#[derive(Clone, Debug)]
pub struct Turn {
    pub id: String,
    pub items: Vec<Item>,
    pub status: &'static str,
    pub error: Value,
    pub started: i64,
    pub completed: Option<i64>,
}
impl Turn {
    pub fn new(id: impl Into<String>, started: i64) -> Self {
        Self { id: id.into(), items: vec![], status: "inProgress", error: Value::Null, started, completed: None }
    }
    pub fn begin() -> Self {
        Self::new(new_id(), seconds(None))
    }
    /// `view` is how much of the items it carries: all, a summary, or none.
    pub fn json(&self, view: &str) -> Value {
        let items: Vec<&Value> =
            if view == "notLoaded" { vec![] } else { self.items.iter().map(|item| &item.value).collect() };
        json!({
            "id": self.id, "items": items, "itemsView": view, "status": self.status, "error": self.error,
            "startedAt": self.started, "completedAt": self.completed, "durationMs": null,
        })
    }
    pub fn full(&self) -> Value {
        self.json("full")
    }
}

pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}
/// Whole seconds of a time in milliseconds, or of now.
pub fn seconds(millis: Option<f64>) -> i64 {
    let millis = millis.filter(|value| value.is_finite()).unwrap_or_else(|| Utc::now().timestamp_millis() as f64);
    (millis / 1000.0).floor() as i64
}
pub fn clip_text(block: &Value, units: usize) -> Value {
    let mut block = block.clone();
    if let Some(text) = block["text"].as_str().map(|text| clip(text, units).to_owned()) {
        block["text"] = json!(text);
    }
    block
}

fn blocks(message: &Value) -> impl Iterator<Item = &Value> {
    message["content"].as_array().into_iter().flatten()
}
pub fn text_of(message: &Value) -> String {
    let text = blocks(message).filter(|block| block["type"] == "text").filter_map(|block| block["text"].as_str());
    text.filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n")
}
/// What was typed, without the reminders DSH appends to a message.
pub fn visible(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once("<system-reminder>") {
        let Some((_, after)) = after.split_once("</system-reminder>") else { break };
        out.push_str(before);
        rest = after;
    }
    out.push_str(rest);
    out.trim().to_owned()
}
/// Whether a person wrote this message; DSH's own carry another source.
fn own(message: &Value) -> bool {
    message["role"] == "user" && (message["source"].is_null() || message["source"]["kind"] == "user")
}
pub fn typed(message: &Value) -> String {
    if own(message) { visible(&text_of(message)) } else { String::new() }
}
pub fn attachment(block: &Value) -> Option<&str> {
    block["attachment"]["attachmentId"].as_str().filter(|_| block["type"] == "image")
}
pub fn images(message: &Value) -> impl Iterator<Item = &Value> {
    blocks(message).filter(|block| attachment(block).is_some())
}
/// Pictures a person attached to their own message.
pub fn typed_images(message: &Value) -> Vec<&Value> {
    if own(message) { images(message).collect() } else { vec![] }
}
fn starts_turn(message: &Value) -> bool {
    !typed(message).is_empty() || !typed_images(message).is_empty()
}

/// The media type and bytes of a picture sent inline.
pub fn data_image(url: &str) -> Option<(String, Vec<u8>)> {
    let (media, data) = url.strip_prefix("data:")?.split_once(";base64,")?;
    let kind = media.strip_prefix("image/")?;
    if kind.is_empty() || !kind.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-')) {
        return None;
    }
    let data: String = data.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = STANDARD.decode(data).ok().filter(|bytes| !bytes.is_empty())?;
    Some((media.to_lowercase(), bytes))
}

pub fn arguments(value: &Value) -> Value {
    match value.as_str() {
        Some(text) => serde_json::from_str(text).unwrap_or_else(|_| json!({ "raw": text })),
        None => value.clone(),
    }
}

/// How a tool call looks on the phone. `cwd` is the conversation's folder.
pub fn tool_item(block: &Value, cwd: Option<&str>) -> Value {
    let args = arguments(&block["arguments"]);
    let (id, name) = (&block["id"], block["name"].as_str().unwrap_or(""));
    let text = |key: &str| args[key].as_str();
    let signed = |sign: char, text: &Value| {
        let lines = text.as_str().unwrap_or("").split('\n').map(|line| format!("{sign}{line}"));
        lines.collect::<Vec<_>>().join("\n")
    };
    if matches!(name, "bash" | "pwsh" | "bash_persistent" | "pwsh_persistent")
        && let Some(command) = text("command")
    {
        return json!({
            "type": "commandExecution", "id": id, "status": "inProgress", "command": command,
            "cwd": text("workdir").or(cwd).unwrap_or(""), "processId": null, "source": "agent", "commandActions": [],
            "aggregatedOutput": null, "exitCode": null, "durationMs": null,
        });
    }
    if let ("edit" | "write", Some(path)) = (name, text("file_path")) {
        let (kind, diff) = if name == "edit" {
            let (old, new) = (signed('-', &args["old_string"]), signed('+', &args["new_string"]));
            (json!({ "type": "update", "move_path": null }), format!("@@\n{old}\n{new}"))
        } else {
            (json!({ "type": "add" }), signed('+', &args["content"]))
        };
        let changes = json!([{ "path": path, "kind": kind, "diff": diff }]);
        return json!({ "type": "fileChange", "id": id, "status": "inProgress", "changes": changes });
    }
    match name {
        "codex_image_generate" => {
            return json!({ "type": "imageGeneration", "id": id, "status": "inProgress", "revisedPrompt": text("prompt"), "result": "" });
        }
        "web_search" => {
            let queries = args["queries"].as_array().into_iter().flatten().filter_map(Value::as_str);
            let queries: Vec<&str> = queries.filter(|query| !query.is_empty()).collect();
            if let Some(first) = queries.first() {
                let action = json!({ "type": "search", "query": first, "queries": queries });
                return json!({ "type": "webSearch", "id": id, "query": queries.join(" · "), "action": action, "results": null });
            }
        }
        "web_fetch" => {
            if let Some(url) = text("url") {
                let action = json!({ "type": "openPage", "url": url });
                return json!({ "type": "webSearch", "id": id, "query": url, "action": action, "results": null });
            }
        }
        "chatgpt_connectors_call" => {
            if let Some(tool) = text("name") {
                let input = if args["arguments"].is_null() { json!({}) } else { args["arguments"].clone() };
                return json!({
                    "type": "mcpToolCall", "id": id, "status": "inProgress", "server": "chatgpt", "tool": tool,
                    "arguments": input, "result": null, "error": null, "durationMs": null,
                });
            }
        }
        _ => {}
    }
    json!({
        "type": "dynamicToolCall", "id": id, "status": "inProgress", "namespace": null, "tool": name, "arguments": args,
        "contentItems": null, "success": null, "durationMs": null,
    })
}

/// Put a tool's result on the item that showed the call.
pub fn finish_tool(item: &mut Item, message: &Value, pictures: &Pictures) {
    let failed = message["isError"] == true;
    let text = text_of(message);
    let asset = images(message).find_map(|block| pictures.assets.get(attachment(block)?)).cloned();
    let value = &mut item.value;
    value["status"] = json!(if failed { "failed" } else { "completed" });
    match value["type"].as_str().unwrap_or("") {
        "commandExecution" => {
            value["aggregatedOutput"] = json!(text);
            value["exitCode"] = json!(i32::from(failed));
        }
        "imageGeneration" => {
            // The phone's picture view takes base64; without it the call failed.
            let data = images(message).find_map(|block| pictures.urls.get(attachment(block)?));
            let data = data.and_then(|url| url.split_once(',')).map(|(_, data)| data);
            value["result"] = json!(data.unwrap_or(""));
            if let Some(asset) = &asset {
                value["fileId"] = json!(asset.file);
            }
            if data.is_none() {
                value["status"] = json!("failed");
            }
        }
        "dynamicToolCall" => {
            let shown = images(message).filter_map(|block| pictures.shown(block));
            let shown = shown.map(|url| json!({ "type": "inputImage", "imageUrl": url }));
            value["contentItems"] = std::iter::once(json!({ "type": "inputText", "text": text })).chain(shown).collect();
            value["success"] = json!(!failed);
        }
        "mcpToolCall" if failed => {
            let text = clip(&text, 500);
            value["error"] = json!({ "message": if text.is_empty() { "The connector tool failed" } else { text } });
        }
        "mcpToolCall" => {
            value["result"] = json!({ "content": [{ "type": "text", "text": text }], "structuredContent": null });
        }
        _ => {}
    }
    let parsed = blocks(message).filter(|block| block["type"] == "text").filter_map(|block| block["text"].as_str());
    let state = parsed.filter_map(|text| serde_json::from_str::<Value>(text).ok()).find(|value| value.is_object() || value.is_array());
    item.output = Some(Output { asset, state });
}

/// Whether the file an answer names is the one a tool presented. The path is
/// only compared, never opened.
fn same_file(path: &str, named: &str) -> bool {
    let slashes = |text: &str| text.replace('\\', "/").trim_start_matches("./").to_owned();
    let (path, name) = (slashes(path), slashes(named));
    let windows = path.len() > 2 && path.as_bytes()[0].is_ascii_alphabetic() && &path[1..3] == ":/";
    let (path, name) = if windows { (path.to_lowercase(), name.to_lowercase()) } else { (path, name) };
    path == name || !name.contains('/') && path.rsplit('/').next() == Some(&name)
}

/// `text` with every Markdown picture's target replaced where `with` gives one.
fn replace_pictures(text: &str, with: impl Fn(&str) -> Option<String>) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = rest.find("![") {
        let found = rest[at + 2..].find(']').map(|end| at + 2 + end).and_then(|alt| {
            let target = rest[alt + 1..].strip_prefix('(')?;
            let end = target.find(')').filter(|end| *end > 0)?;
            Some((alt, &target[..end], alt + 2 + end + 1))
        });
        let Some((alt, target, end)) = found else {
            out.push_str(&rest[..at + 2]);
            rest = &rest[at + 2..];
            continue;
        };
        match with(target.trim().trim_start_matches('<').trim_end_matches('>')) {
            Some(url) => out.push_str(&format!("{}({url})", &rest[..=alt])),
            None => out.push_str(&rest[..end]),
        }
        rest = &rest[end..];
    }
    out + rest
}

impl Turn {
    /// Add the turn's finished pictures to its last answer: one a tool made, or
    /// the full preview of exactly the sketch that was finished. Doing it again
    /// only renews links that have changed.
    pub fn link_pictures(&mut self) {
        let mut previews: HashMap<(String, i64), &Asset> = HashMap::new();
        let (mut outputs, mut sketches, mut last) = (Vec::<Asset>::new(), Vec::<String>::new(), None);
        for (at, item) in self.items.iter().enumerate() {
            let Some(output) = item.output.as_ref().filter(|_| item.value["status"] == "completed") else { continue };
            let mut asset = None;
            if item.is("imageGeneration") {
                asset = output.asset.as_ref();
            } else if item.is("dynamicToolCall") && item.value["tool"] == "codex_sketch" && item.value["success"] == true {
                let args = &item.value["arguments"];
                let key = output.state.as_ref().and_then(|state| {
                    Some((state["documentId"].as_str()?.to_owned(), state["revision"].as_i64()?))
                });
                let full = args["action"] == "preview"
                    && args["box"].is_null()
                    && (args["mode"].is_null() || args["mode"] == "full");
                if let (true, Some(key), Some(asset)) = (full, &key, &output.asset) {
                    previews.insert(key.clone(), asset);
                }
                if args["action"] == "finish" {
                    asset = output.asset.as_ref().or_else(|| previews.get(key.as_ref()?).copied());
                    sketches.extend(asset.map(|asset| asset.file.clone()));
                }
            }
            if let Some(asset) = asset {
                if !outputs.iter().any(|held| held.file == asset.file) {
                    outputs.push(asset.clone());
                }
                last = Some(at);
            }
        }
        let Some(last) = last else { return };
        let Some(answer) = self.items.iter().rposition(|item| item.is("agentMessage")).filter(|at| *at > last) else {
            return;
        };
        let mut text = self.items[answer].value["text"].as_str().unwrap_or("").to_owned();
        for (file, before) in &self.items[answer].linked {
            if let Some(now) = outputs.iter().find(|asset| asset.file == *file && asset.url != *before) {
                text = text.replace(before.as_str(), &now.url);
            }
        }
        if let [only] = &outputs[..]
            && sketches.contains(&only.file)
        {
            let presented = self.items.iter().filter(|item| item.is("dynamicToolCall") && item.value["tool"] == "present");
            let presented = presented.flat_map(|item| item.value["arguments"]["files"].as_array().into_iter().flatten());
            let presented: Vec<&str> = presented.filter_map(|file| file["path"].as_str()).collect();
            text = replace_pictures(&text, |named| {
                presented.iter().any(|path| same_file(path, named)).then(|| only.url.clone())
            });
        }
        for asset in &outputs {
            if !text.contains(&asset.url) {
                text.push_str(&format!("\n\n![Image]({})", asset.url));
            }
        }
        let item = &mut self.items[answer];
        item.linked = outputs.into_iter().map(|asset| (asset.file, asset.url)).collect();
        item.value["text"] = json!(text);
    }
}

/// The turns of a conversation's messages. `index` keeps a message whose only
/// content is a picture nobody has read yet.
pub fn project(messages: &[Value], at: Option<f64>, pictures: &Pictures, cwd: Option<&str>, index: bool) -> Vec<Turn> {
    let mut turns: Vec<Turn> = Vec::new();
    let (mut open, mut calls) = (false, HashMap::<&str, (usize, usize)>::new());
    for message in messages {
        let id = message["id"].as_str().unwrap_or("");
        match message["role"].as_str().unwrap_or("") {
            "user" => {
                let (text, attached) = (typed(message), typed_images(message));
                let shown: Vec<Value> = attached
                    .iter()
                    .filter_map(|block| pictures.shown(block))
                    .map(|url| json!({ "type": "image", "url": url }))
                    .collect();
                if text.is_empty() && shown.is_empty() && !(index && !attached.is_empty()) {
                    continue;
                }
                let text = (!text.is_empty()).then(|| json!({ "type": "text", "text": text, "text_elements": [] }));
                let content: Value = text.into_iter().chain(shown).collect();
                let mut turn = Turn::new(id, seconds(at));
                turn.items.push(Item::new(json!({ "type": "userMessage", "id": id, "clientId": null, "content": content })));
                turns.push(turn);
                open = true;
            }
            "assistant" => {
                if !std::mem::replace(&mut open, true) {
                    turns.push(Turn::new(id, seconds(at)));
                }
                let place = turns.len() - 1;
                let items = &mut turns[place].items;
                for (at, block) in blocks(message).enumerate() {
                    let id = format!("{id}:{at}");
                    match block["type"].as_str().unwrap_or("") {
                        "text" => items.push(Item::message(&id, block["text"].as_str().unwrap_or(""))),
                        "reasoning" => items.push(Item::new(
                            json!({ "type": "reasoning", "id": id, "summary": [], "content": [block["text"]] }),
                        )),
                        "tool-call" => {
                            calls.insert(block["id"].as_str().unwrap_or(""), (place, items.len()));
                            items.push(Item::new(tool_item(block, cwd)));
                        }
                        _ => {}
                    }
                }
            }
            // A message sent meanwhile can have opened the next turn already.
            "tool" => {
                if let Some((turn, item)) = message["toolCallId"].as_str().and_then(|call| calls.get(call)) {
                    finish_tool(&mut turns[*turn].items[*item], message, pictures);
                }
            }
            _ => {}
        }
    }
    turns.retain(|turn| !turn.items.is_empty());
    for turn in &mut turns {
        turn.status = "completed";
        turn.completed = Some(turn.started);
        turn.link_pictures();
    }
    turns
}

/// The messages of the newest `limit` turns.
pub fn recent(messages: &[Value], limit: usize) -> &[Value] {
    let (mut turns, mut oldest) = (0, 0);
    for (at, message) in messages.iter().enumerate().rev() {
        if starts_turn(message) {
            turns += 1;
            if turns > limit {
                return &messages[oldest..];
            }
            oldest = at;
        }
    }
    messages
}

/// Offset paging over a whole list: the cursor is the next offset.
pub fn page(list: Vec<Value>, params: &Value) -> Value {
    let start = match &params["cursor"] {
        Value::String(text) => text.trim().parse::<usize>().unwrap_or(0),
        value => value.as_u64().unwrap_or(0) as usize,
    };
    let limit = params["limit"].as_u64().filter(|limit| *limit > 0).map_or(list.len(), |limit| limit as usize);
    let end = start.saturating_add(limit);
    let next = (end < list.len()).then(|| end.to_string());
    let data: Vec<Value> = list.into_iter().skip(start).take(limit).collect();
    json!({ "data": data, "nextCursor": next, "backwardsCursor": null })
}

/// A conversation as a phone thread.
#[derive(Default)]
pub struct Thread {
    pub id: String,
    pub title: Option<String>,
    pub preview: Option<String>,
    pub cwd: Option<String>,
    pub created: Option<f64>,
    pub updated: Option<f64>,
    pub running: bool,
    pub turns: Vec<Value>,
    pub project: Value,
    pub source: Option<String>,
}
impl Thread {
    pub fn json(self) -> Value {
        let updated = seconds(self.updated.or(self.created));
        json!({
            "id": self.id, "sessionId": self.id, "forkedFromId": null, "parentThreadId": null,
            "preview": self.preview.as_ref().or(self.title.as_ref()).map_or("", String::as_str), "ephemeral": false,
            "modelProvider": "dsh", "createdAt": seconds(self.created), "updatedAt": updated, "recencyAt": updated,
            "status": if self.running { json!({ "type": "active", "activeFlags": [] }) } else { json!({ "type": "idle" }) },
            "path": null, "cwd": self.cwd.unwrap_or_default(), "cliVersion": "dsh", "source": { "custom": "dsh" },
            "threadSource": self.source.as_deref().unwrap_or("dsh"), "agentNickname": null, "agentRole": null,
            "gitInfo": null, "name": self.title, "turns": self.turns, "historyMode": "legacy", "section": null,
            "sectionEnteredAt": null, "projectId": self.project, "canAcceptDirectInput": true, "extra": null,
        })
    }
}

#[cfg(test)]
#[path = "turns_tests.rs"]
mod tests;
