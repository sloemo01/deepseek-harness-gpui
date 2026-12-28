use super::*;
use crate::{
    host::{Connection, Host, Outgoing},
    relay::Response,
    turns::visible,
    voice::{Far, Net1, Work, offer::Offer},
};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use tokio::sync::{mpsc, watch};

/// Enough of JSON Schema for the protocol's own files.
fn problem(schema: &Value, root: &Value, value: &Value, at: &str) -> Option<String> {
    let list = |key: &str| schema[key].as_array().map_or(&[][..], Vec::as_slice);
    if let Some(path) = schema["$ref"].as_str() {
        let target = root.pointer(path.trim_start_matches('#')).expect("a known definition");
        return problem(target, root, value, at);
    }
    let is = |kind: &str| match kind {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        _ => value.is_object(),
    };
    let kinds: Vec<&str> = match &schema["type"] {
        Value::Null => vec![],
        Value::Array(kinds) => kinds.iter().filter_map(Value::as_str).collect(),
        kind => kind.as_str().into_iter().collect(),
    };
    if !kinds.is_empty() && !kinds.iter().any(|kind| is(kind)) {
        return Some(format!("{at} is {value}, not {kinds:?}"));
    }
    if !list("enum").is_empty() && !list("enum").contains(value) {
        return Some(format!("{at} is {value}, which is not one of its values"));
    }
    if schema["minimum"].as_f64().zip(value.as_f64()).is_some_and(|(least, value)| value < least) {
        return Some(format!("{at} is too small"));
    }
    for (key, all) in [("anyOf", false), ("oneOf", false), ("allOf", true)] {
        let found: Vec<_> = list(key).iter().map(|schema| problem(schema, root, value, at)).collect();
        let wrong = found.iter().flatten().count();
        if if all { wrong > 0 } else { wrong > 0 && wrong == found.len() } {
            return found.into_iter().flatten().max_by_key(|text| text.matches('/').count());
        }
    }
    if let Some(fields) = value.as_object() {
        if let Some(missing) = list("required").iter().filter_map(Value::as_str).find(|key| !fields.contains_key(*key)) {
            return Some(format!("{at} has no {missing}"));
        }
        for (key, value) in fields {
            let rule = schema["properties"].get(key).or(schema.get("additionalProperties"));
            let found = rule.filter(|rule| rule.is_object()).and_then(|rule| problem(rule, root, value, &format!("{at}/{key}")));
            if found.is_some() {
                return found;
            }
        }
    }
    let items = value.as_array().into_iter().flatten().enumerate().filter(|_| schema["items"].is_object());
    items.filter_map(|(index, item)| problem(&schema["items"], root, item, &format!("{at}/{index}"))).next()
}
fn conforms(name: &str, value: &Value) {
    let file = format!("{}/tests/fixtures/app-server/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let schema: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    if let Some(problem) = problem(&schema, &schema, value, "") {
        panic!("{name}: {problem}\n{value}");
    }
}

type Reply = Result<Value, Fault>;
struct Fake {
    folder: tempfile::TempDir,
    chats: Mutex<HashMap<String, Conversation>>,
    calls: Mutex<Vec<(&'static str, Value)>>,
    /// Answers that take the place of the usual ones, by method.
    replies: Mutex<HashMap<&'static str, VecDeque<Reply>>>,
    /// Held shut, a message waits to be taken in.
    gate: watch::Sender<bool>,
    idle: watch::Sender<bool>,
    speed: Mutex<HashMap<String, String>>,
    held: Arc<Mutex<Vec<String>>>,
    preset: Mutex<String>,
    archived: Mutex<Vec<String>>,
    publishes: bool,
    pictures: watch::Sender<bool>,
    compacts: Mutex<Option<Reply>>,
    working: watch::Sender<bool>,
    waiting: Mutex<Vec<Value>>,
    /// Nothing can be written down.
    full: AtomicBool,
}
struct Release(Arc<Mutex<Vec<String>>>, String);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.lock().unwrap().retain(|held| *held != self.1);
    }
}
#[async_trait]
impl Dsh for Fake {
    async fn call(&self, method: &'static str, request: Value) -> Reply {
        self.calls.lock().unwrap().push((method, request.clone()));
        if method == "session/prompt" {
            self.gate.subscribe().wait_for(|open| *open).await.unwrap();
        }
        if let Some(reply) = self.replies.lock().unwrap().get_mut(method).and_then(VecDeque::pop_front) {
            return reply;
        }
        let folder = self.path();
        Ok(match method {
            "session/list" => json!({ "items": [
                { "sessionId": "s1", "updatedAt": 1_700_000_100_000_i64, "blank": false, "cwd": folder, "running": false,
                  "projections": { "values": { "title": "Fix build" } } },
                { "sessionId": "s2", "updatedAt": 1_700_000_000_000_i64, "blank": false, "cwd": "/elsewhere", "running": true,
                  "projections": { "values": { "title": null } } },
                { "sessionId": "empty", "updatedAt": 1, "blank": true, "cwd": folder, "running": false },
                { "sessionId": "child", "updatedAt": 1, "blank": false, "cwd": folder, "running": false, "origin": "subagent" },
            ] }),
            "session/search" => json!({ "items": [{ "sessionId": "s2", "snippet": "…the needle…" }], "hasMore": false }),
            "session/modelCatalog" => json!({
                "default": { "provider": "openai-codex", "model": "gpt-6" },
                "groups": [{ "id": "openai-codex", "name": "Codex", "models": [
                    { "id": "gpt-6", "name": "GPT-6", "reasoning": {
                        "efforts": [{ "id": "low", "name": "Low" }, { "id": "high", "name": "High" }], "defaultEffort": "high" } },
                    { "id": "plain", "name": "Plain" },
                ] }],
            }),
            "session/create" | "session/fork" => json!({ "sessionId": "s1" }),
            "session/selectModel" => json!({ "selected": request }),
            "workspace/archiveSession" => {
                self.archived.lock().unwrap().push(request["sessionId"].as_str().unwrap().into());
                json!({})
            }
            "workspace/unarchiveSession" => {
                self.archived.lock().unwrap().clear();
                json!({})
            }
            _ => json!({ "accepted": true }),
        })
    }
    async fn open(&self, id: &str) -> Result<(), Fault> {
        self.read(id).await.map(drop)
    }
    async fn read(&self, id: &str) -> Result<Arc<Conversation>, Fault> {
        self.chats.lock().unwrap().get(id).cloned().map(Arc::new).ok_or_else(|| Fault::no_thread(id))
    }
    async fn idle(&self, _: &str) {
        self.idle.subscribe().wait_for(|idle| *idle).await.unwrap();
    }
    async fn compact(&self, _: &str, stop: &CancellationToken) -> Option<Result<bool, Fault>> {
        let reply = self.compacts.lock().unwrap().take()?;
        tokio::select! {
            _ = stop.cancelled() => Some(Err(Fault::cancelled())),
            _ = self.idle("") => Some(reply.map(|value| value == true)),
        }
    }
    fn workspaces(&self) -> Vec<Value> {
        vec![json!({ "id": "w1", "path": self.path(), "title": "App", "sessionIds": ["s1"], "createdAt": 1_700_000_000_000_i64, "updatedAt": 1_700_000_100_000_i64 })]
    }
    fn archived(&self) -> Vec<String> {
        self.archived.lock().unwrap().clone()
    }
    fn permission(&self, _: &str) -> Option<String> {
        Some(self.preset.lock().unwrap().clone())
    }
    fn set_permission(&self, _: &str, preset: &str) {
        *self.preset.lock().unwrap() = preset.into();
    }
    async fn tokens(&self, _: &str) -> Value {
        json!({
            "tokenUsage": { "uncachedInputTokens": 10, "outputTokens": 5, "cacheReadTokens": 2, "cacheWriteTokens": 0 },
            "contextPressure": { "pressureTokens": 100, "contextWindow": 272_000 },
        })
    }
    async fn skills(&self, _: &str) -> Vec<Value> {
        vec![json!({ "name": "review-pr", "description": "Review", "path": "/s" })]
    }
    async fn picture(&self, _: &str, attachment: &Value) -> Result<(String, Vec<u8>), Fault> {
        self.pictures.subscribe().wait_for(|open| *open).await.unwrap();
        Ok(("image/png".into(), attachment["attachmentId"].as_str().unwrap().into()))
    }
    async fn publish(&self, _: &str, data: &[u8]) -> Option<Asset> {
        let name = String::from_utf8(data.into()).unwrap();
        self.publishes.then(|| Asset { url: format!("https://files.example/{name}"), file: name })
    }
    async fn quota(&self) -> Option<Value> {
        Some(json!({ "planType": "pro", "rateLimits": [{ "id": "codex", "name": "Codex", "windows": [
            { "usedPercent": 40, "windowSeconds": 18_000, "resetsAt": 1_900_000_000 }, { "usedPercent": 10, "windowSeconds": 604_800 },
        ] }] }))
    }
    async fn profile(&self) -> Option<Value> {
        Some(json!({ "available": true, "lifetimeTokens": 9_000_000, "peakDailyTokens": 500_000, "currentStreakDays": 3,
            "longestStreakDays": 9, "longestRunningTurnSeconds": 1200, "days": [{ "date": "2026-10-13", "tokens": 1000 }] }))
    }
    fn model(&self, _: &str, model: &str) -> Model {
        let tiers = vec![json!({ "id": "priority", "name": "Fast", "description": "1.5x speed" })];
        if model == "gpt-6" { Model { images: true, tiers, upgrade: Some(("gpt-7".into(), None)) } } else { Model::default() }
    }
    fn speed(&self, id: &str) -> Option<String> {
        self.speed.lock().unwrap().get(id).cloned()
    }
    async fn set_speed(&self, id: &str, mode: &str) -> Result<(), Fault> {
        self.speed.lock().unwrap().insert(id.into(), mode.into());
        Ok(())
    }
    fn hold_speed(&self, _: &str, mode: &str) -> Option<Hold> {
        self.held.lock().unwrap().push(mode.into());
        Some(Box::new(Release(self.held.clone(), mode.into())))
    }
    fn working(&self, _: &str) -> bool {
        *self.working.borrow()
    }
    fn waiting(&self, _: &str) -> Vec<Value> {
        self.waiting.lock().unwrap().clone()
    }
    fn note(&self, _: &str, message: Value) -> bool {
        assert!(!self.working(""), "a note never comes between an agent's steps");
        self.waiting.lock().unwrap().push(message);
        true
    }
    async fn flush(&self, _: &str) -> bool {
        !self.full.load(SeqCst)
    }
    async fn hangs_up(&self, text: &str) -> bool {
        text == "bye"
    }
}
impl Fake {
    fn path(&self) -> String {
        self.folder.path().canonicalize().unwrap().display().to_string()
    }
    fn called(&self, method: &str) -> Vec<Value> {
        self.calls.lock().unwrap().iter().filter(|(name, _)| *name == method).map(|(_, request)| request.clone()).collect()
    }
    fn reply(&self, method: &'static str, reply: Reply) {
        self.replies.lock().unwrap().entry(method).or_default().push_back(reply);
    }
    fn chat(&self, change: impl FnOnce(&mut Conversation)) {
        let mut chats = self.chats.lock().unwrap();
        let chat = chats.get_mut("s1").unwrap();
        change(chat);
        chat.revision += 1;
    }
}
fn user(id: &str, text: &str) -> Value {
    json!({ "role": "user", "id": id, "content": [{ "type": "text", "text": text }] })
}
fn assistant(id: &str, text: &str) -> Value {
    json!({ "role": "assistant", "id": id, "content": [{ "type": "text", "text": text }] })
}
fn call(id: &str, name: &str, args: Value) -> Value {
    json!({ "type": "tool-call", "id": id, "name": name, "arguments": args.to_string() })
}
fn result(call: &str, text: &str) -> Value {
    json!({ "role": "tool", "id": format!("r-{call}"), "toolCallId": call, "content": [{ "type": "text", "text": text }] })
}
fn picture(id: &str) -> Value {
    json!({ "type": "image", "attachment": { "attachmentId": id, "mediaType": "image/png", "bytes": 3 } })
}
fn said(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

struct Setup {
    dsh: Arc<Fake>,
    bridge: Bridge,
    host: Arc<Host>,
}
fn setup_with(publishes: bool, net: Option<Arc<Net1>>) -> Setup {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join("src")).unwrap();
    std::fs::write(folder.path().join("src/main.js"), "x").unwrap();
    let chat = Conversation {
        messages: vec![user("u0", "opening question"), assistant("a0", "opening answer")],
        created: Some(1_700_000_000_000.0),
        cwd: Some(folder.path().canonicalize().unwrap().display().to_string()),
        branch: "one".into(),
        ..Conversation::default()
    };
    let dsh = Arc::new(Fake {
        chats: Mutex::new(HashMap::from([("s1".into(), chat.clone()), ("s2".into(), Conversation::default())])),
        calls: Mutex::default(),
        replies: Mutex::default(),
        gate: watch::channel(true).0,
        idle: watch::channel(false).0,
        speed: Mutex::default(),
        held: Arc::default(),
        preset: Mutex::new("workspace-write".into()),
        archived: Mutex::default(),
        publishes,
        pictures: watch::channel(true).0,
        compacts: Mutex::default(),
        working: watch::channel(false).0,
        waiting: Mutex::default(),
        full: AtomicBool::new(false),
        folder,
    });
    let voice = net.map(|net| VoiceSetup { net, user_agent: "dsh/1".into(), folder: None });
    let options = Options { dsh: dsh.clone(), user_agent: "dsh/1".into(), config: None, home: "/home/me".into(), voice };
    let bridge = Bridge::new(options);
    Setup { host: Host::new(Arc::new(bridge.clone())), bridge, dsh }
}
fn setup() -> Setup {
    setup_with(false, None)
}
/// A phone that has connected, with everything it was sent.
struct Hand {
    line: Connection,
    phone: Phone,
    inbox: mpsc::UnboundedReceiver<Outgoing>,
    seen: Vec<Value>,
    next: u64,
}
impl Setup {
    fn phone(&self, stream: &str) -> Hand {
        let (phone, inbox) = crate::host::tests::phone(&format!("me/{stream}"), "me");
        let line = self.host.serve(phone.clone());
        line.receive(json!({ "method": "initialized" }));
        Hand { line, phone, inbox, seen: vec![], next: 0 }
    }
    fn commit(&self, message: Value) {
        self.dsh.chat(|chat| chat.messages.push(message.clone()));
        let kind = match message["role"].as_str() {
            Some("user") => "user/message",
            Some("tool") => "tool/result",
            _ => "assistant/message",
        };
        self.event(kind, Value::Null, Some(message));
    }
    fn event(&self, kind: &str, data: Value, message: Option<Value>) {
        self.bridge.on_event("s1", Event { kind, data: &data, replaces: false, message });
    }
    fn end(&self, reason: Value) {
        self.event("turn/end", json!({ "reason": reason }), None);
        self.dsh.idle.send_replace(true);
    }
    fn delta(&self, text: &str) {
        self.bridge.on_stream("s1", &json!({ "type": "chunk", "chunk": { "type": "text-delta", "text": text } }));
    }
}
impl Hand {
    async fn read(&mut self) -> Value {
        let next = tokio::time::timeout(Duration::from_secs(900), self.inbox.recv()).await;
        let Outgoing { message, sent } = next.expect("the phone waits for something that never comes").unwrap();
        if let Some(sent) = sent {
            sent.send(Ok(())).unwrap();
        }
        self.seen.push(message.clone());
        message
    }
    fn send(&mut self, method: &str, params: Value) -> u64 {
        self.next += 1;
        self.line.receive(json!({ "id": self.next, "method": method, "params": params }));
        self.next
    }
    async fn answer(&mut self, id: u64) -> Value {
        loop {
            let message = self.read().await;
            if message["id"] == id && message.get("method").is_none() {
                return message;
            }
        }
    }
    async fn ask(&mut self, method: &str, params: Value) -> Value {
        let id = self.send(method, params);
        let answer = self.answer(id).await;
        assert!(answer.get("error").is_none(), "{method}: {answer}");
        answer["result"].clone()
    }
    async fn refused(&mut self, method: &str, params: Value) -> String {
        let id = self.send(method, params);
        let answer = self.answer(id).await;
        answer["error"]["message"].as_str().unwrap_or_else(|| panic!("{method}: {answer}")).into()
    }
    async fn until(&mut self, method: &str) -> Value {
        loop {
            let message = self.read().await;
            if message["method"] == method {
                return message;
            }
        }
    }
    async fn start(&mut self, text: &str) -> String {
        let turn = self.ask("turn/start", json!({ "threadId": "s1", "input": said(text), "clientUserMessageId": format!("c-{text}") })).await;
        turn["turn"]["id"].as_str().unwrap().into()
    }
    fn items(&self, method: &str) -> Vec<Value> {
        self.seen.iter().filter(|note| note["method"] == method).map(|note| note["params"]["item"].clone()).collect()
    }
    /// Everything sent so far has arrived.
    async fn settle(&mut self) {
        tokio::time::sleep(Duration::from_millis(5)).await;
        self.ask("currentTime/read", json!({})).await;
    }
}
fn all(list: &Value, pointer: &str) -> Vec<String> {
    list.as_array().unwrap().iter().map(|entry| entry.pointer(pointer).unwrap().as_str().unwrap_or("").to_owned()).collect()
}
fn everything() -> Vec<Value> {
    let mut ask = user("u1", "build it");
    ask["content"].as_array_mut().unwrap().push(picture("pic"));
    let content = json!([
        { "type": "reasoning", "text": "thinking" }, { "type": "text", "text": "On it." },
        call("c1", "bash", json!({ "command": "git status" })),
        call("c2", "edit", json!({ "file_path": "a.js", "old_string": "x", "new_string": "y\nz" })),
        call("c3", "write", json!({ "file_path": "b.txt", "content": "hi" })),
        call("c4", "codex_image_generate", json!({ "prompt": "a dot" })),
        call("c5", "todo_write", json!({ "todos": [{ "content": "Read", "status": "completed" }] })),
        call("c6", "web_search", json!({ "queries": ["x", "y"] })), call("c7", "web_fetch", json!({ "url": "https://example.com" })),
        call("c8", "chatgpt_connectors_call", json!({ "name": "github.list_prs", "arguments": { "repo": "a/b" } })),
        call("c9", "chatgpt_connectors_call", json!({ "name": "gmail.send", "arguments": {} })),
    ]);
    let mut made = result("c4", "Generated an image.");
    made["content"].as_array_mut().unwrap().push(picture("pic"));
    let failed = |call: &str, text: &str| with(result(call, text), json!({ "isError": true }));
    vec![
        ask,
        json!({ "role": "assistant", "id": "a1", "content": content }),
        result("c1", "clean"),
        failed("c2", "no match"),
        result("c3", "ok"),
        made,
        result("c5", "ok"),
        result("c6", "results"),
        result("c7", "page"),
        result("c8", "3 open"),
        failed("c9", "not approved"),
    ]
}

#[tokio::test(start_paused = true)]
async fn every_answer_has_the_shape_the_phone_decodes() {
    let setup = setup();
    let mut phone = setup.phone("1");
    setup.dsh.chat(|chat| chat.messages = everything());
    let here = setup.dsh.path();
    *setup.dsh.compacts.lock().unwrap() = Some(Ok(json!(false)));
    let asks = [
        ("account/read", json!({}), "GetAccountResponse"),
        ("account/rateLimits/read", json!({}), "GetAccountRateLimitsResponse"),
        ("account/usage/read", Value::Null, "GetAccountTokenUsageResponse"),
        ("model/list", json!({}), "ModelListResponse"),
        ("thread/list", json!({ "limit": 10 }), "ThreadListResponse"),
        ("thread/list", json!({ "archived": true }), "ThreadListResponse"),
        ("thread/loaded/list", json!({}), "ThreadLoadedListResponse"),
        ("thread/read", json!({ "threadId": "s1", "includeTurns": true }), "ThreadReadResponse"),
        ("thread/read", json!({ "threadId": "s1", "includeTurns": false }), "ThreadReadResponse"),
        ("thread/resume", json!({ "threadId": "s1" }), "ThreadResumeResponse"),
        ("thread/resume", json!({ "threadId": "s1", "initialTurnsPage": { "limit": 2 } }), "ThreadResumeResponse"),
        ("thread/resume", json!({ "threadId": "s1", "excludeTurns": true }), "ThreadResumeResponse"),
        ("thread/start", json!({ "projectId": "w1", "model": "x" }), "ThreadStartResponse"),
        ("thread/start", json!({ "ephemeral": true }), "ThreadStartResponse"),
        ("thread/fork", json!({ "threadId": "s1" }), "ThreadForkResponse"),
        ("thread/turns/list", json!({ "threadId": "s1", "limit": 5 }), "ThreadTurnsListResponse"),
        ("thread/turns/list", json!({ "threadId": "s1", "itemsView": "summary" }), "ThreadTurnsListResponse"),
        ("thread/archive", json!({ "threadId": "s1" }), "ThreadArchiveResponse"),
        ("thread/unarchive", json!({ "threadId": "s1" }), "ThreadUnarchiveResponse"),
        ("thread/name/set", json!({ "threadId": "s1", "name": "n" }), "ThreadSetNameResponse"),
        ("skills/list", json!({ "cwds": [here] }), "SkillsListResponse"),
        ("fuzzyFileSearch", json!({ "query": "main", "roots": [here] }), "FuzzyFileSearchResponse"),
        ("fs/getMetadata", json!({ "path": here }), "FsGetMetadataResponse"),
        ("fs/readDirectory", json!({ "path": here }), "FsReadDirectoryResponse"),
        ("fs/createDirectory", json!({ "path": "/Documents/x" }), "FsCreateDirectoryResponse"),
        ("config/read", json!({}), "ConfigReadResponse"),
        ("configRequirements/read", json!({}), "ConfigRequirementsReadResponse"),
        ("modelProvider/capabilities/read", json!({}), "ModelProviderCapabilitiesReadResponse"),
        ("experimentalFeature/list", json!({}), "ExperimentalFeatureListResponse"),
        ("thread/compact/start", json!({ "threadId": "s1" }), "ThreadCompactStartResponse"),
    ];
    for (method, params, shape) in asks {
        conforms(shape, &phone.ask(method, params).await);
    }
    setup.dsh.idle.send_replace(true);
    phone.until("turn/completed").await;
    let image = "data:image/png;base64,cG5n";
    let input = json!([{ "type": "text", "text": "go" }, { "type": "image", "url": image }]);
    conforms("TurnStartResponse", &phone.ask("turn/start", json!({ "threadId": "s1", "input": input })).await);
    for note in phone.seen.iter().filter(|note| note.get("method").is_some()) {
        conforms("ServerNotification", note);
    }
}

#[tokio::test(start_paused = true)]
async fn everything_sent_during_a_turn_has_the_shape_the_phone_decodes() {
    let setup = setup();
    let mut phone = setup.phone("1");
    setup.dsh.chat(|chat| chat.messages.clear());
    let turn = phone.start("build it").await;
    setup.bridge.on_stream("s1", &json!({ "type": "start" }));
    setup.delta("On ");
    for message in everything().into_iter().skip(1) {
        setup.commit(message);
        phone.settle().await;
    }
    setup.event("compaction/start", json!({}), None);
    setup.event("compaction/end", json!({}), None);
    setup.bridge.on_stream("s1", &json!({ "type": "end", "outcome": { "kind": "committed", "eventType": "assistant/message" } }));
    setup.event("session/title", json!({ "title": "Fix build" }), None);
    let stop = CancellationToken::new();
    for (request, method, decision, outcome) in [
        (json!({ "toolName": "bash", "callId": "c1", "reason": "run" }), "item/commandExecution/requestApproval", "accept", "allowed-once"),
        (json!({ "toolName": "edit", "callId": "c2", "displayReason": { "en": "edit" } }), "item/fileChange/requestApproval", "decline", "rejected"),
        (json!({ "toolName": "other" }), "item/commandExecution/requestApproval", "cancel", "cancelled"),
    ] {
        let (asked, answered) = tokio::join!(setup.bridge.on_approval("s1", &request, &stop), async {
            let asked = phone.until(method).await;
            phone.line.receive(json!({ "id": asked["id"], "result": { "decision": decision } }));
            asked
        });
        assert_eq!(asked, Some(outcome));
        conforms("ServerRequest", &answered);
        assert_eq!(answered["params"]["turnId"], turn);
    }
    let questions = json!({ "wait": { "callId": "c9" }, "questions": [
        { "id": "q1", "header": "Color", "question": "Which?", "options": [{ "label": "Red", "description": "r" }, { "label": "Blue" }] },
        { "id": "q2", "question": "Why?", "detail": "In short" },
    ] });
    let (answer, asked) = tokio::join!(setup.bridge.on_question("s1", &questions, &stop), async {
        let asked = phone.until("item/tool/requestUserInput").await;
        let answers = json!({ "q1": { "answers": ["Red", "and more"] }, "q2": { "answers": [] } });
        phone.line.receive(json!({ "id": asked["id"], "result": { "answers": answers } }));
        asked
    });
    conforms("ServerRequest", &asked);
    assert_eq!(asked["params"]["questions"][1]["question"], "Why?\n\nIn short");
    assert_eq!(answer.unwrap()["answers"], json!([{ "id": "q1", "selected": ["Red"], "custom": "and more" }, { "id": "q2", "selected": [] }]));
    setup.end(json!({ "kind": "completed" }));
    phone.until("turn/completed").await;
    let notes = || phone.seen.iter().filter(|note| note.get("method").is_some() && note.get("id").is_none());
    for method in ["turn/plan/updated", "thread/tokenUsage/updated", "thread/name/updated"] {
        assert!(notes().any(|note| note["method"] == method), "{method}");
    }
    let done = phone.items("item/completed");
    for kind in ["imageGeneration", "webSearch", "mcpToolCall", "contextCompaction", "fileChange", "commandExecution"] {
        assert!(done.iter().any(|item| item["type"] == kind), "{kind}");
    }
    let sent: Vec<&Value> = done.iter().filter(|item| item["type"] == "mcpToolCall").collect();
    assert_eq!((&sent[0]["result"]["content"][0]["text"], &sent[1]["error"]["message"]), (&json!("3 open"), &json!("not approved")));
    notes().for_each(|note| conforms("ServerNotification", note));
}

#[tokio::test(start_paused = true)]
async fn a_message_keeps_one_id_from_the_phone_to_the_history() {
    let setup = setup();
    let mut phone = setup.phone("1");
    // The same words as an earlier message are still a message of their own.
    let turn = phone.start("opening question").await;
    let shown = phone.items("item/started")[0].clone();
    assert_eq!((&shown["clientId"], &shown["type"]), (&json!("c-opening question"), &json!("userMessage")));
    setup.delta("Writing ");
    setup.delta("now");
    let turns = async |phone: &mut Hand| phone.ask("thread/read", json!({ "threadId": "s1" })).await["thread"]["turns"].clone();
    let seen = turns(&mut phone).await;
    assert_eq!(all(&seen, "/status"), ["completed", "inProgress"]);
    let mut own = user("u1", "opening question");
    own["content"].as_array_mut().unwrap().push(json!({ "type": "text", "text": "<system-reminder>private</system-reminder>" }));
    setup.commit(own);
    let seen = turns(&mut phone).await;
    assert_eq!((seen.as_array().unwrap().len(), &seen[1]["id"]), (2, &json!(turn)));
    assert_eq!((&seen[1]["items"][0]["id"], &seen[1]["items"][1]["text"]), (&shown["id"], &json!("Writing now")));
    let writing = seen[1]["items"][1]["id"].clone();
    setup.commit(assistant("a1", "Writing now, done."));
    setup.end(Value::Null);
    let done = phone.until("turn/completed").await["params"]["turn"].clone();
    assert_eq!((&done["status"], &done["error"], all(&done["items"], "/type")), (&json!("completed"), &Value::Null, vec!["userMessage".into(), "agentMessage".into()]));
    let after = turns(&mut phone).await;
    assert_eq!((after[1]["id"].clone(), after[1]["items"].clone()), (json!(turn), done["items"].clone()));
    assert_eq!((&after[1]["items"][1]["id"], &after[1]["items"][1]["text"]), (&writing, &json!("Writing now, done.")));
    assert_eq!(after[1]["items"][0]["clientId"], "c-opening question");
    assert_eq!(phone.items("item/completed").iter().filter(|item| item["type"] == "agentMessage").count(), 1);
    assert_eq!(visible(after[1]["items"][0]["content"][0]["text"].as_str().unwrap()), "opening question");
}

#[tokio::test(start_paused = true)]
async fn failures_reach_the_phone_and_free_the_conversation() {
    let setup = setup();
    let mut phone = setup.phone("1");
    phone.start("one").await;
    assert_eq!(phone.refused("turn/start", json!({ "threadId": "s1", "input": said("two") })).await, BUSY);
    setup.delta("half");
    setup.bridge.on_stream("s1", &json!({ "type": "end", "outcome": { "kind": "abandoned" } }));
    assert_eq!(phone.until("item/completed").await["params"]["item"]["text"], "half");
    setup.end(json!({ "kind": "error", "error": { "message": "The model is overloaded" } }));
    assert_eq!(phone.until("error").await["params"]["error"]["message"], "The model is overloaded");
    assert_eq!(phone.until("turn/completed").await["params"]["turn"]["status"], "failed");
    setup.dsh.reply("session/prompt", Err(Fault::host("session/agent-busy", "no room")));
    let why = phone.refused("turn/start", json!({ "threadId": "s1", "input": said("two") })).await;
    assert_eq!(why, "DSH did not accept the message: no room");
    setup.dsh.reply("session/prompt", Ok(json!({ "accepted": false })));
    phone.refused("turn/start", json!({ "threadId": "s1", "input": said("two") })).await;
    phone.start("three").await;
    for (input, why) in [
        (json!([]), "Send some text"),
        (json!([{ "type": "image", "url": "https://example.com/x.png" }]), "sent inline"),
        (json!((0..9).map(|_| json!({ "type": "image", "url": "data:image/png;base64,eA==" })).collect::<Vec<_>>()), "At most 8"),
    ] {
        assert!(phone.refused("thread/queue/add", json!({ "threadId": "s1", "input": input })).await.contains(why));
    }
    assert_eq!(phone.ask("thread/queue/list", json!({ "threadId": "s1" })).await["data"], json!([]));
    assert!(phone.refused("turn/start", json!({ "threadId": "gone", "input": said("x") })).await.contains("Thread not found: gone"));
    assert_eq!(phone.refused("thread/unknown", json!({})).await, "Method not found: thread/unknown");
}

#[tokio::test(start_paused = true)]
async fn a_turn_is_stopped_where_it_stands() {
    let setup = setup();
    let mut phone = setup.phone("1");
    let turn = phone.start("one").await;
    phone.ask("turn/interrupt", json!({ "threadId": "s1", "turnId": "another" })).await;
    assert!(setup.dsh.called("session/cancel").is_empty());
    phone.ask("turn/interrupt", json!({ "threadId": "s1", "turnId": turn })).await;
    phone.ask("turn/interrupt", json!({ "threadId": "s1", "turnId": turn })).await;
    assert_eq!(setup.dsh.called("session/cancel").len(), 1);
    setup.end(json!({ "kind": "aborted" }));
    assert_eq!(phone.until("turn/completed").await["params"]["turn"]["status"], "interrupted");
    // Stopped while DSH is still taking the message in: the late turn is cancelled too.
    setup.dsh.gate.send_replace(false);
    let start = phone.send("turn/start", json!({ "threadId": "s1", "input": said("two"), "serviceTierForTurn": "priority" }));
    phone.until("turn/started").await;
    assert_eq!(*setup.dsh.held.lock().unwrap(), ["fast"]);
    phone.send("turn/interrupt", json!({ "threadId": "s1" }));
    assert_eq!(phone.answer(start).await["error"], json!({ "code": -32800, "message": "Turn start cancelled" }));
    assert!(setup.dsh.held.lock().unwrap().is_empty());
    let before = setup.dsh.called("session/cancel").len();
    setup.dsh.gate.send_replace(true);
    phone.settle().await;
    assert_eq!(setup.dsh.called("session/cancel").len(), before + 1);
    // A message DSH never answers is given up after half a minute.
    setup.dsh.gate.send_replace(false);
    let started = Instant::now();
    phone.refused("turn/start", json!({ "threadId": "s1", "input": said("three") })).await;
    assert_eq!(started.elapsed().as_secs(), 30);
}

#[tokio::test(start_paused = true)]
async fn queued_messages_follow_one_after_another() {
    let setup = setup();
    let mut phone = setup.phone("1");
    phone.start("one").await;
    let add = |text: &str| json!({ "threadId": "s1", "input": said(text), "clientUserMessageId": text });
    let mut ids = vec![];
    for text in ["two", "three", "four"] {
        ids.push(phone.ask("thread/queue/add", add(text)).await["queuedSubmission"]["id"].clone());
    }
    assert_eq!(phone.ask("thread/queue/add", add("two")).await["queuedSubmission"]["id"], ids[0], "a repeated submission is the same one");
    phone.ask("thread/queue/reorder", json!({ "threadId": "s1", "queuedSubmissionIds": [ids[2], "gone"] })).await;
    assert_eq!(phone.ask("thread/queue/delete", json!({ "threadId": "s1", "queuedSubmissionId": ids[1] })).await["deleted"], true);
    assert_eq!(phone.ask("thread/queue/delete", json!({ "threadId": "s1", "queuedSubmissionId": ids[1] })).await["deleted"], false);
    assert_eq!(phone.refused("thread/queue/start", json!({ "threadId": "s1" })).await, BUSY);
    let list = phone.ask("thread/queue/list", json!({ "threadId": "s1" })).await;
    assert_eq!(all(&list["data"], "/clientUserMessageId"), ["four", "two"]);
    setup.end(Value::Null);
    let mut started = vec![];
    for _ in 0..2 {
        phone.until("turn/completed").await;
        phone.until("turn/started").await;
        started.push(phone.until("item/started").await["params"]["item"]["clientId"].clone());
    }
    assert_eq!(started, ["four", "two"]);
    phone.until("turn/completed").await;
    let prompts = setup.dsh.called("session/prompt");
    assert_eq!((prompts.len(), &prompts[1]["requestId"], &prompts[2]["requestId"]), (3, &ids[2], &ids[0]));
    assert_eq!(phone.ask("thread/queue/list", json!({ "threadId": "s1" })).await["data"], json!([]));
    // One that DSH refuses stays, and nothing tries it again by itself.
    setup.dsh.reply("session/prompt", Err(Fault::internal("no")));
    phone.refused("thread/queue/add", add("five")).await;
    phone.settle().await;
    assert_eq!(phone.ask("thread/queue/list", json!({ "threadId": "s1" })).await["data"].as_array().unwrap().len(), 1);
    assert_eq!(setup.dsh.called("session/prompt").len(), 4);
}

#[tokio::test(start_paused = true)]
async fn a_message_is_added_only_to_the_turn_it_is_meant_for() {
    let setup = setup();
    let mut phone = setup.phone("1");
    let steer = |turn: &str, text: &str| json!({ "threadId": "s1", "expectedTurnId": turn, "input": said(text) });
    assert!(phone.refused("turn/steer", steer("x", "more")).await.contains("not active"));
    let turn = phone.start("one").await;
    assert!(phone.refused("turn/steer", steer("x", "more")).await.contains("not active"));
    assert!(phone.refused("turn/steer", steer(&turn, "")).await.contains("Send some text"));
    let answer = phone.ask("turn/steer", steer(&turn, "more")).await;
    conforms("TurnSteerResponse", &answer);
    assert_eq!((&answer["turnId"], &setup.dsh.called("session/prompt")[1]["mode"]), (&json!(turn), &json!("steer")));
    // One DSH is still taking in holds the turn open, and starts nothing late.
    setup.dsh.gate.send_replace(false);
    let late = phone.send("turn/steer", steer(&turn, "late"));
    phone.settle().await;
    setup.end(Value::Null);
    phone.settle().await;
    assert!(!phone.seen.iter().any(|note| note["method"] == "turn/completed"));
    setup.dsh.gate.send_replace(true);
    phone.until("turn/completed").await;
    let answered = phone.seen.iter().find(|message| message["id"] == late).cloned();
    assert_eq!(answered.expect("the late message was answered")["result"]["turnId"], turn);
    assert_eq!(setup.dsh.called("session/cancel").len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_question_waits_for_a_phone_that_dropped() {
    let setup = setup();
    let mut phone = setup.phone("1");
    let (request, stop) = (json!({ "toolName": "bash", "callId": "c" }), CancellationToken::new());
    assert_eq!(setup.bridge.on_approval("s1", &request, &stop).await, None, "nobody drives a turn");
    phone.start("one").await;
    let asking = tokio::spawn({
        let (bridge, request, stop) = (setup.bridge.clone(), request.clone(), stop.clone());
        async move { bridge.on_approval("s1", &request, &stop).await }
    });
    let flags = phone.until("thread/status/changed").await["params"]["status"]["activeFlags"].clone();
    assert_eq!(flags, json!(["waitingOnApproval"]));
    phone.until("item/commandExecution/requestApproval").await;
    phone.line.close();
    let gone = phone.phone.clone();
    tokio::time::sleep(Duration::from_secs(60)).await;
    let mut back = setup.phone("2");
    let asked = back.until("item/commandExecution/requestApproval").await;
    assert!(gone.gone());
    back.line.receive(json!({ "id": asked["id"], "result": { "decision": "acceptForSession" } }));
    assert_eq!(asking.await.unwrap(), Some("allowed-once"));
    // The turn's updates reach the new connection too.
    setup.delta("still here");
    back.until("item/agentMessage/delta").await;
    // A phone that stays away leaves the question to DSH.
    back.line.close();
    let started = Instant::now();
    assert_eq!(setup.bridge.on_approval("s1", &request, &stop).await, None);
    assert!(started.elapsed() <= Duration::from_secs(121));
}

#[tokio::test(start_paused = true)]
async fn one_phone_gets_each_update_once() {
    let setup = setup();
    let (mut old, mut new) = (setup.phone("1"), setup.phone("2"));
    old.ask("thread/resume", json!({ "threadId": "s1" })).await;
    new.ask("thread/resume", json!({ "threadId": "s1" })).await;
    setup.event("session/title", json!({ "title": "One" }), None);
    assert_eq!(new.until("thread/name/updated").await["params"]["threadName"], "One");
    old.settle().await;
    assert!(!old.seen.iter().any(|note| note["method"] == "thread/name/updated"));
}

#[tokio::test(start_paused = true)]
async fn history_comes_in_pages_that_stay_put() {
    let setup = setup();
    let mut phone = setup.phone("1");
    setup.dsh.chat(|chat| chat.messages = (0..8).flat_map(|at| [user(&format!("u{at}"), "ask"), assistant(&format!("a{at}"), "say")]).collect());
    let ask = |more: Value| with(json!({ "threadId": "s1" }), more);
    let first = phone.ask("thread/turns/list", ask(json!({ "limit": 2, "itemsView": "notLoaded" }))).await;
    assert_eq!((all(&first["data"], "/id"), first["data"][0]["items"].clone()), (vec!["u7".into(), "u6".into()], json!([])));
    let next = phone.ask("thread/turns/list", ask(json!({ "limit": 2, "cursor": first["nextCursor"] }))).await;
    assert_eq!((all(&next["data"], "/id"), &next["data"][0]["items"][1]["text"]), (vec!["u5".into(), "u4".into()], &json!("say")));
    let numbered = phone.ask("thread/turns/list", ask(json!({ "limit": 1, "cursor": "2" }))).await;
    assert_eq!(all(&numbered["data"], "/id"), ["u5"]);
    let items = phone.ask("thread/items/list", ask(json!({ "turnId": "u3" }))).await;
    assert_eq!(all(&items["data"], "/item/id"), ["u3", "a3:0"]);
    let anchored = phone.ask("thread/items/list", ask(json!({ "turnId": "u3", "cursor": { "type": "item", "itemId": "u3" } }))).await;
    assert_eq!(all(&anchored["data"], "/item/id"), ["a3:0"]);
    assert_eq!(phone.refused("thread/items/list", ask(json!({ "turnId": "none" }))).await, "Turn not found");
    assert_eq!(phone.refused("thread/turns/list", ask(json!({ "itemsView": "all" }))).await, "Invalid turn items view");
    for (order, expected) in [("desc", ["u7", "u6", "u5", "u4", "u3"]), ("asc", ["u0", "u1", "u2", "u3", "u4"])] {
        let page = json!({ "limit": 50, "sortDirection": order });
        let resumed = phone.ask("thread/resume", ask(json!({ "initialTurnsPage": page }))).await;
        assert_eq!(all(&resumed["initialTurnsPage"]["data"], "/id"), expected);
        assert_eq!((&resumed["thread"]["turns"], &resumed["thread"]["historyMode"]), (&json!([]), &json!("paginated")));
        assert!(resumed["initialTurnsPage"]["nextCursor"].is_string() && resumed["itemsBackwardsCursor"].is_string());
    }
    let resumed = phone.ask("thread/resume", ask(json!({ "initialTurnsPage": { "limit": 1 } }))).await;
    let older = phone.ask("thread/turns/list", ask(json!({ "limit": 1, "cursor": resumed["initialTurnsPage"]["nextCursor"] }))).await;
    assert_eq!(all(&older["data"], "/id"), ["u6"]);
    setup.dsh.chat(|chat| chat.branch = "two".into());
    for cursor in [first["nextCursor"].clone(), json!("2")] {
        assert!(phone.refused("thread/turns/list", ask(json!({ "cursor": cursor }))).await.contains("Resume the thread"));
    }
}

#[tokio::test(start_paused = true)]
async fn conversations_are_found_by_folder_project_title_and_words() {
    let setup = setup();
    let mut phone = setup.phone("1");
    let mut list = async |params: Value| all(&phone.ask("thread/list", params).await["data"], "/id");
    assert_eq!(list(json!({})).await, ["s1", "s2"]);
    assert_eq!(list(json!({ "cwd": setup.dsh.path() })).await, ["s1"]);
    assert_eq!(list(json!({ "projectId": "w1" })).await, ["s1"]);
    assert_eq!(list(json!({ "excludedThreadIds": ["s1"] })).await, ["s2"]);
    assert_eq!(list(json!({ "limit": 1, "cursor": "1" })).await, ["s2"]);
    assert_eq!(list(json!({ "searchTerm": "fix" })).await, ["s1", "s2"]);
    setup.dsh.reply("session/search", Err(Fault::internal("no search here")));
    assert_eq!(list(json!({ "searchTerm": "FIX" })).await, ["s1"]);
    let hits = phone.ask("thread/search", json!({ "searchTerm": "needle" })).await;
    assert_eq!((&hits["data"][0]["thread"]["id"], &hits["data"][0]["snippet"]), (&json!("s2"), &json!("…the needle…")));
    assert_eq!(phone.refused("thread/search", json!({ "searchTerm": " " })).await, "searchTerm is required");
    let found = phone.ask("thread/searchOccurrences", json!({ "threadId": "s1", "searchTerm": "answer" })).await;
    assert_eq!((&found["data"][0]["itemId"], &found["data"][0]["turnCursor"]), (&json!("a0:0"), &json!("0")));
    phone.ask("thread/archive", json!({ "threadId": "s1" })).await;
    assert_eq!(setup.dsh.called("workspace/archiveSession")[0]["stopActivity"], true);
    assert_eq!(all(&phone.ask("thread/list", json!({ "archived": true })).await["data"], "/id"), ["s1"]);
}

#[tokio::test(start_paused = true)]
async fn a_new_chat_starts_where_and_how_the_phone_says() {
    let setup = setup();
    let mut phone = setup.phone("1");
    let here = setup.dsh.path();
    phone.ask("config/batchWrite", json!({ "edits": [{ "keyPath": "model", "value": "openai-codex/gpt-6" }, { "keyPath": "model_reasoning_effort", "value": "max" }] })).await;
    for (params, created) in [
        (json!({ "projectId": "w1" }), json!({ "workspaceId": "w1" })),
        (json!({ "cwd": here }), json!({ "workspaceId": "w1" })),
        (json!({ "cwd": format!("{here}/src") }), json!({ "cwd": format!("{here}/src") })),
        (json!({ "cwd": "/Documents/Codex/2026-01-01/new-chat" }), json!({})),
    ] {
        phone.ask("thread/start", with(params, json!({ "threadSource": "user" }))).await;
        assert_eq!(setup.dsh.called("session/create").pop().unwrap(), created);
    }
    let picked = setup.dsh.called("session/selectModel");
    assert_eq!((&picked[0]["model"], &picked[0]["reasoningEffort"]), (&json!("gpt-6"), &json!("high")), "the nearest effort the model has");
    let resumed = phone.ask("thread/resume", json!({ "threadId": "s1" })).await;
    assert_eq!((&resumed["model"], &resumed["reasoningEffort"], &resumed["thread"]["threadSource"]), (&json!("openai-codex/gpt-6"), &json!("high"), &json!("user")));
    // What the conversation's log says wins as soon as it says something new.
    setup.dsh.chat(|chat| chat.model = Some(Selection { provider: "openai-codex".into(), model: "plain".into(), effort: None }));
    assert_eq!(phone.ask("thread/resume", json!({ "threadId": "s1" })).await["model"], "openai-codex/plain");
    setup.dsh.chat(|chat| chat.model = Some(Selection { provider: "gone".into(), model: "gone".into(), effort: None }));
    assert_eq!(phone.ask("thread/resume", json!({ "threadId": "s1" })).await["model"], "openai-codex/gpt-6");
    // A refused effort is dropped rather than losing the model.
    setup.dsh.reply("session/selectModel", Err(Fault::host("session/model-unavailable", "Unknown reasoning effort")));
    phone.ask("thread/settings/update", json!({ "threadId": "s1", "model": "other/new", "effort": "high" })).await;
    let last = setup.dsh.called("session/selectModel").pop().unwrap();
    assert_eq!(last, json!({ "sessionId": "s1", "provider": "other", "model": "new" }));
}

#[tokio::test(start_paused = true)]
async fn a_turn_takes_the_phones_permission_speed_skill_and_pictures() {
    let setup = setup();
    let mut phone = setup.phone("1");
    let upload = json!({ "path": "/tmp/photo.png", "dataBase64": "R0lGODlhAQABAAAAACw=" });
    phone.ask("fs/writeFile", upload).await;
    let input = json!([
        { "type": "skill", "name": "review-pr" }, { "type": "skill", "name": "../bad" }, { "type": "text", "text": "this" },
        { "type": "localImage", "path": "/tmp/photo.png" },
    ]);
    let params = json!({ "threadId": "s1", "input": input, "sandboxPolicy": { "type": "dangerFullAccess" }, "serviceTier": "priority" });
    phone.ask("turn/start", params).await;
    let sent = setup.dsh.called("session/prompt").pop().unwrap();
    assert_eq!(sent["content"], json!([
        { "type": "text", "text": "/review-pr this" },
        { "type": "image", "data": "R0lGODlhAQABAAAAACw=", "mediaType": "image/gif", "name": "phone-image" },
    ]));
    assert_eq!((&sent["mode"], setup.dsh.permission("s1").as_deref(), setup.dsh.speed("s1").as_deref()), (&json!("queue"), Some("danger-full-access"), Some("fast")));
    let settings = phone.ask("thread/resume", json!({ "threadId": "s1" })).await;
    assert_eq!((&settings["approvalPolicy"], &settings["serviceTier"]), (&json!("never"), &json!("priority")));
    setup.end(Value::Null);
    phone.until("turn/completed").await;
    phone.ask("turn/start", json!({ "threadId": "s1", "input": said("x"), "serviceTier": null })).await;
    assert_eq!(setup.dsh.speed("s1").as_deref(), Some("standard"));
}

#[tokio::test(start_paused = true)]
async fn a_finished_picture_comes_before_the_answer_that_shows_it() {
    let setup = setup_with(true, None);
    let mut phone = setup.phone("1");
    phone.start("draw").await;
    setup.commit(user("u1", "draw"));
    setup.commit(json!({ "role": "assistant", "id": "a1", "content": [call("c", "codex_image_generate", json!({ "prompt": "dot" }))] }));
    setup.dsh.pictures.send_replace(false);
    let mut made = result("c", "done");
    made["content"].as_array_mut().unwrap().push(picture("pic"));
    setup.commit(made);
    setup.commit(assistant("a2", "Here it is."));
    setup.end(Value::Null);
    phone.settle().await;
    assert!(!phone.seen.iter().any(|note| note["method"] == "turn/completed"), "the turn waits for its picture");
    setup.dsh.pictures.send_replace(true);
    let turn = phone.until("turn/completed").await["params"]["turn"].clone();
    let done = phone.items("item/completed");
    assert_eq!(all(&json!(done), "/type"), ["userMessage", "imageGeneration", "agentMessage"]);
    assert_eq!((&done[1]["result"], &done[1]["fileId"]), (&json!("cGlj"), &json!("pic")));
    let answer = "Here it is.\n\n![Image](https://files.example/pic)";
    assert_eq!((&done[2]["text"], &turn["items"][2]["text"]), (&json!(answer), &json!(answer)));
    let page = phone.ask("thread/turns/list", json!({ "threadId": "s1", "limit": 1 })).await;
    assert_eq!(page["data"][0]["items"], turn["items"]);
}

#[tokio::test(start_paused = true)]
async fn pictures_share_their_places_and_each_is_read_once() {
    let setup = setup();
    let own = |at: usize| json!({ "role": "user", "id": format!("u{at}"), "content": [picture(&format!("own{at}"))] });
    let tool = |at: usize| json!({ "role": "tool", "toolCallId": "c", "content": [picture(&format!("tool{at}"))] });
    let messages: Vec<Value> = (0..10).map(own).chain((0..10).map(tool)).chain([own(9)]).collect();
    let count = async |messages: &[Value]| {
        let pictures = setup.bridge.pictures("s1", messages, &CancellationToken::new()).await.urls;
        let of = |kind: &str| pictures.keys().filter(|id| id.starts_with(kind)).count();
        (of("own"), of("tool"), pictures.contains_key("own9"))
    };
    assert_eq!(count(&messages).await, (6, 6, true));
    assert_eq!(count(&messages[..10]).await, (10, 0, true));
    assert_eq!(count(&messages[9..]).await, (1, 10, true));
}

#[tokio::test(start_paused = true)]
async fn compacting_is_a_turn_of_its_own() {
    let setup = setup();
    let mut phone = setup.phone("1");
    let mut run = async |reply: Reply, stop: bool| {
        *setup.dsh.compacts.lock().unwrap() = Some(reply);
        setup.dsh.idle.send_replace(stop);
        phone.ask("thread/compact/start", json!({ "threadId": "s1" })).await;
        if !stop {
            phone.ask("turn/interrupt", json!({ "threadId": "s1" })).await;
            setup.dsh.idle.send_replace(true);
        }
        let turn = phone.until("turn/completed").await["params"]["turn"].clone();
        (turn["status"].as_str().unwrap().to_owned(), turn["items"].as_array().unwrap().len(), turn["error"]["message"].clone())
    };
    assert_eq!(run(Ok(json!(true)), true).await, ("completed".into(), 1, Value::Null));
    assert_eq!(run(Ok(json!(false)), true).await, ("completed".into(), 0, Value::Null));
    assert_eq!(run(Err(Fault::internal("too short")), true).await, ("failed".into(), 0, json!("too short")));
    assert_eq!(run(Ok(json!(true)), false).await, ("interrupted".into(), 0, Value::Null));
}

#[tokio::test(start_paused = true)]
async fn a_new_chat_is_named_without_asking_a_model() {
    let setup = setup();
    let mut phone = setup.phone("1");
    phone.start("Fix the build on Windows, please, it fails").await;
    let thread = phone.ask("thread/start", json!({ "ephemeral": true })).await["thread"].clone();
    assert_eq!(thread["ephemeral"], true);
    phone.ask("turn/start", json!({ "threadId": thread["id"], "input": said("Name this chat") })).await;
    let named = phone.items("item/completed").pop().unwrap();
    assert_eq!(named["text"], "Fix the build on Windows, please, it");
    assert_eq!(setup.dsh.called("session/prompt").len(), 1);
}

#[tokio::test(start_paused = true)]
async fn files_and_git_stay_inside_dshs_folders() {
    let setup = setup();
    let mut phone = setup.phone("1");
    let why = phone.refused("command/exec", json!({ "command": ["rm", "-rf", "x"], "cwd": setup.dsh.path() })).await;
    assert!(why.contains("Not available on a DSH host"), "{why}");
    phone.ask("fuzzyFileSearch/sessionStart", json!({ "sessionId": "f", "roots": [setup.dsh.path()] })).await;
    phone.send("fuzzyFileSearch/sessionUpdate", json!({ "sessionId": "f", "query": "main" }));
    let found = phone.until("fuzzyFileSearch/sessionUpdated").await;
    assert_eq!(found["params"]["files"][0]["path"], "src/main.js");
    let outside = phone.ask("fuzzyFileSearch", json!({ "query": "hosts", "roots": ["/etc"] })).await;
    assert_eq!(outside["files"], json!([]));
    let skills = phone.ask("skills/list", json!({})).await;
    assert_eq!((&skills["data"][0]["cwd"], &skills["data"][0]["skills"][0]["name"]), (&json!(setup.dsh.path()), &json!("review-pr")));
}

#[tokio::test(start_paused = true)]
async fn after_it_is_closed_no_phone_starts_anything() {
    let setup = setup();
    let mut phone = setup.phone("1");
    setup.bridge.close();
    assert_eq!(phone.refused("turn/start", json!({ "threadId": "s1", "input": said("x") })).await, "Turn start cancelled");
    assert!(setup.dsh.called("session/prompt").is_empty());
}

/// A DSH whose calls the voice service takes.
fn with_voice() -> (Setup, Arc<Net1>) {
    let made = Response { status: 201, location: Some("/calls/rtc_test_test".into()), body: json!("v=0 theirs"), ..Response::default() };
    let net = Arc::new(Net1::answering(made));
    (setup_with(false, Some(net.clone())), net)
}
async fn settle() {
    tokio::time::sleep(Duration::from_millis(5)).await;
}
fn joined(net: &Net1) -> Far {
    net.far.lock().unwrap().pop_front().expect("the call was joined")
}
impl Setup {
    async fn voice_call(&self, net: &Net1) -> Far {
        let offer = Offer { sdp: "v=0 mine", voice: "cove", language: "ja" };
        let answer = self.bridge.start_voice("s1", &offer, &CancellationToken::new()).await;
        assert_eq!(answer.unwrap(), "v=0 theirs");
        settle().await;
        joined(net)
    }
    /// The agent takes up the message it was sent last.
    fn begin(&self, request: Option<&Value>) {
        self.dsh.working.send_replace(true);
        self.event("turn/start", Value::Null, None);
        if let Some(request) = request {
            self.event("user/message", json!({ "source": { "kind": "user", "rpcId": request["requestId"] } }), None);
        }
    }
    fn queued(&self) -> Vec<String> {
        let sent = self.dsh.called("session/prompt");
        sent.iter().map(|sent| format!("{} {}", sent["mode"].as_str().unwrap(), sent["content"][0]["text"].as_str().unwrap())).collect()
    }
    fn status(&self, key: &str) -> Value {
        self.bridge.voice().unwrap().status("s1")[key].clone()
    }
    /// DSH's question, which `form` answers unless a call or a phone does.
    async fn question(&self, request: Value, form: Value) -> Value {
        let stop = CancellationToken::new();
        let screen = self.bridge.asks_on_screen("s1", &request);
        let answer = match self.bridge.on_question("s1", &request, &stop).await {
            Some(answer) => answer,
            None => {
                tokio::time::sleep(Duration::from_millis(50)).await;
                form
            }
        };
        if let Some(screen) = screen {
            screen.answered(Some(&answer));
        }
        answer
    }
}
fn choice() -> Value {
    json!({ "questions": [{ "id": "choose", "question": "どちらの方式にしますか？", "options": [{ "label": "標準" }, { "label": "詳細" }] }] })
}
fn find(said: &[String], text: &str) -> Option<String> {
    said.iter().find(|said| said.contains(text)).cloned()
}

#[tokio::test(start_paused = true)]
async fn spoken_requests_queue_behind_whatever_the_agent_does() {
    for origin in ["voice", "native", "reopened"] {
        let (setup, net) = with_voice();
        if origin == "native" {
            setup.dsh.working.send_replace(true);
        } else {
            setup.dsh.gate.send_replace(false);
        }
        let mut far = setup.voice_call(&net).await;
        if origin != "native" {
            far.delegate("first", "Check the documentation").await;
            assert_eq!(setup.queued(), ["queue Check the documentation"]);
        }
        if origin == "reopened" {
            setup.dsh.gate.send_replace(true);
            settle().await;
            setup.begin(setup.dsh.called("session/prompt").last());
            setup.dsh.chat(|chat| {
                chat.messages.push(user("u1", "The chosen colour is blue. <system-reminder>internal secret</system-reminder>"));
                chat.messages.push(result("c", "private tool output"));
            });
            far.done("assistant", "The last call was about the blue option.").await;
            assert!(setup.bridge.voice().unwrap().stop("s1"));
            far = setup.voice_call(&net).await;
            let history = far.texts();
            assert!(history.iter().all(|said| said.starts_with("commentary")), "{history:?}");
            let history = history.concat();
            assert!(history.contains("chosen colour is blue") && history.contains("last call was about the blue option"), "{history}");
            assert!(!history.contains("internal secret") && !history.contains("private tool output"));
            assert!(setup.dsh.waiting("s1").is_empty(), "the agent is still working");
        }
        far.delegate("followup", "Focus on the Windows setup").await;
        if origin == "voice" {
            assert_eq!(setup.queued().len(), 1, "one after the other");
            setup.dsh.gate.send_replace(true);
            settle().await;
            setup.begin(setup.dsh.called("session/prompt").first());
        }
        settle().await;
        assert_eq!(setup.queued().last().unwrap(), "queue Focus on the Windows setup");
        assert_eq!(setup.queued().len(), if origin == "native" { 1 } else { 2 });
        assert!(far.texts().iter().any(|said| said.starts_with("followup commentary")));
        assert_eq!(setup.status("working"), true, "{origin}");

        // A choice is made on the screen, whatever is said meanwhile.
        let mut phone = setup.phone("1");
        phone.ask("thread/resume", json!({ "threadId": "s1" })).await;
        let chosen = json!({ "answers": [{ "id": "choose", "selected": ["詳細"] }] });
        let answered = {
            let asking = setup.question(choice(), chosen.clone());
            let talking = async {
                settle().await;
                assert!(far.texts().last().unwrap().contains("speakable: [SCREEN_CHOICE]"));
                assert_eq!(setup.status("awaitingScreenAnswer"), true);
                for text in ["2番でお願いします", "Option two", "la deuxième option"] {
                    far.done("user", text).await;
                }
            };
            tokio::join!(asking, talking).0
        };
        settle().await;
        assert_eq!(answered, chosen);
        assert_eq!(setup.status("awaitingScreenAnswer"), false);
        assert!(find(&far.texts(), "[\"詳細\"]").unwrap().contains("commentary: "));
        assert_eq!(setup.queued().len(), if origin == "native" { 1 } else { 2 });

        let lead = "I found the Windows setup.";
        setup.delta(lead);
        assert_eq!(find(&far.texts(), lead), None, "only whole messages are told");
        setup.commit(assistant("answer", &format!("{lead} It needs one change.")));
        settle().await;
        let told = find(&far.texts(), lead).unwrap();
        assert!(told.contains("It needs one change."), "{told}");
        assert!(told.starts_with(if origin == "voice" { "first commentary" } else { "commentary" }), "{origin}: {told}");
        setup.dsh.working.send_replace(false);
        setup.event("turn/end", Value::Null, None);
        assert_eq!(setup.status("working"), false);
        setup.begin(setup.dsh.called("session/prompt").last());
        setup.commit(assistant("second", "Queued task finished"));
        settle().await;
        assert!(find(&far.texts(), "Queued task finished").unwrap().starts_with("followup"));
        assert!(setup.dsh.called("session/cancel").is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn a_question_the_voice_cannot_put_goes_to_the_screen() {
    let (setup, net) = with_voice();
    let far = setup.voice_call(&net).await;
    let ask = |text: &str| json!({ "questions": [{ "id": "q", "question": text }] });
    let typed = json!({ "answers": [{ "id": "q", "selected": [], "custom": "typed on screen" }] });
    // Nobody is heard asking it, so it is asked where it can be read.
    assert_eq!(setup.question(ask("What next?"), typed.clone()).await, typed);
    let (bridge, request) = (setup.bridge.clone(), ask("Which city?"));
    let asking = tokio::spawn(async move { bridge.on_question("s1", &request, &CancellationToken::new()).await });
    settle().await;
    far.done("assistant", "Which city?").await;
    far.done("user", "Shenzhen").await;
    let spoken = asking.await.unwrap().unwrap();
    assert_eq!(spoken, json!({ "answers": [{ "id": "q", "selected": [], "custom": "Shenzhen" }] }));
}

#[tokio::test(start_paused = true)]
async fn a_phones_call_runs_turns_and_hears_their_answers() {
    let (setup, net) = with_voice();
    let mut phone = setup.phone("1");
    let start = json!({ "threadId": "s1", "transport": { "type": "existingCall", "callId": "rtc_abc" }, "realtimeSessionId": "S1" });
    assert_eq!(phone.ask("thread/realtime/start", start).await, json!({}));
    phone.until("thread/realtime/started").await;
    let mut far = joined(&net);
    far.delegate("d1", "run the tests").await;
    phone.until("turn/started").await;
    setup.commit(assistant("a1", "They all pass."));
    setup.end(json!({ "kind": "completed" }));
    phone.until("turn/completed").await;
    settle().await;
    assert!(find(&far.texts(), "They all pass.").unwrap().starts_with("d1 "));
    let listening: Vec<String> = setup.bridge.state().watching["s1"].iter().map(|phone| phone.id().to_owned()).collect();
    assert_eq!(listening, ["me/1"], "the call's own listener is gone");
    phone.ask("thread/realtime/appendSpeech", json!({ "threadId": "s1", "text": "Say this" })).await;
    settle().await;
    assert_eq!(far.texts(), ["speakable: Say this"]);
    phone.ask("thread/realtime/stop", json!({ "threadId": "s1" })).await;
    phone.settle().await;
    assert!(phone.seen.iter().any(|told| told["method"] == "thread/realtime/closed"));
    assert!(!setup.bridge.voice().unwrap().active("s1"));
    // A call that cannot be joined says so.
    phone.ask("thread/realtime/start", json!({ "threadId": "s1", "transport": { "type": "webrtc" } })).await;
    assert!(phone.until("thread/realtime/error").await["params"]["message"].as_str().unwrap().contains("could not connect"));
    assert_eq!(phone.until("thread/realtime/closed").await["params"]["reason"], "error");
}

// tests/voice-context.test.mjs
#[tokio::test(start_paused = true)]
async fn a_note_waits_for_the_next_turn_and_is_left_once() {
    let (setup, _) = with_voice();
    let work = super::voice::Worker(Arc::downgrade(&setup.bridge.0));
    assert!(work.record("s1", "Confirmed transcript", "call1").await);
    let note = setup.dsh.waiting("s1").pop().unwrap();
    assert_eq!((&note["id"], &note["source"]["kind"]), (&json!("call1"), &json!("codex-subscription-voice")));
    assert!(setup.dsh.called("session/prompt").is_empty(), "no turn was started");
    let ids = ["call1".to_owned(), "missing".to_owned()];
    assert_eq!(work.recorded("s1", &ids).await, ["call1"]);
    assert!(work.record("s1", "Confirmed transcript", "call1").await);
    assert_eq!(setup.dsh.waiting("s1").len(), 1);
    let read = setup.dsh.waiting.lock().unwrap().pop().unwrap();
    setup.dsh.chat(|chat| chat.messages.push(read));
    assert_eq!(work.recorded("s1", &ids).await, ["call1"]);
    assert!(work.record("s1", "Confirmed transcript", "call1").await);
    assert!(setup.dsh.waiting("s1").is_empty());

    // One that is not written down yet counts as missing.
    setup.dsh.full.store(true, SeqCst);
    setup.dsh.working.send_replace(true);
    let later = async {
        settle().await;
        assert!(setup.dsh.waiting("s1").is_empty());
        setup.dsh.working.send_replace(false);
        setup.dsh.idle.send_replace(true);
    };
    let (recorded, ()) = tokio::join!(work.record("s1", "Keep pending", "call2"), later);
    assert!(!recorded);
    assert_eq!(setup.dsh.waiting("s1").len(), 1);
    assert!(work.recorded("s1", &["call2".into()]).await.is_empty());
}
