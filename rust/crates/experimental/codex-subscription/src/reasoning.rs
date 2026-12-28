//! Keeping the cached prompt when a chat's reasoning effort changes
//! (reasoning-updates.js, subscription-reasoning.js). The first effort stays in
//! the request, and each later choice is an input item placed where it was made,
//! so the text before it is unchanged. What was sent is stored with the answer
//! it led to and checked against the chat before it is used again.
use dsh_llm_llm::units::u085b::{
    message::{Message, RequestMessage},
    types::{ContentBlock, FinishReason, GenerateOptions, ReplayEnvelope, StreamChunk},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, OnceLock},
};

const KEY: &str = "codexReasoningV1";
const ITEMS: usize = 20_000;
pub(crate) const BYTES: usize = 16 * 1024 * 1024;
const UPDATES: usize = 128;
const SESSIONS: usize = 256;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Boundary {
    offset: usize,
    hash: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    offset: usize,
    hash: String,
    effort: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    version: u8,
    scope: String,
    envelope: String,
    baseline: String,
    updates: Vec<Update>,
    last: Boundary,
}
/// `State` as an answer carries it, with the answer it belongs to.
#[derive(Serialize, Deserialize)]
struct Saved {
    state: State,
    content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window: Option<String>,
}

pub(crate) fn hash(text: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(text))
}
fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
fn switchable(effort: &str) -> bool {
    matches!(effort, "low" | "medium" | "high" | "xhigh" | "max" | "disabled")
}
pub(crate) fn bounded(value: &impl Serialize, left: usize) -> Option<String> {
    serde_json::to_string(value).ok().filter(|text| text.len() <= left)
}
pub(crate) fn digest(value: &impl Serialize) -> Option<String> {
    bounded(value, BYTES).map(hash)
}

impl State {
    fn valid(&self) -> bool {
        let mut after = None;
        self.version == 1
            && [&self.scope, &self.envelope, &self.last.hash].iter().all(|text| is_hash(text))
            && switchable(&self.baseline)
            && self.last.offset <= ITEMS
            && self.updates.len() <= UPDATES
            && self.updates.iter().all(|update| {
                let later = after.is_none_or(|offset| update.offset > offset);
                after = Some(update.offset);
                later
                    && update.offset <= self.last.offset
                    && is_hash(&update.hash)
                    && switchable(&update.effort)
            })
    }
}

/// Why a request keeps its effort as it is.
type Skip = &'static str;
#[derive(Debug)]
enum Rewritten {
    /// The request must go out unchanged.
    Skipped(#[allow(dead_code, reason = "named in test failures")] Skip),
    /// The same input was already sent with another effort.
    Conflict,
    Done { body: Value, state: State },
}

/// `previous` is what the chat already sent; without it only a `fresh` history,
/// one known to be complete, may start.
fn rewrite(body: &Value, scope: &str, previous: Option<&State>, fresh: bool) -> Rewritten {
    use Rewritten::{Conflict, Done, Skipped};
    let (Some(input), Some(selected)) = (
        body["input"].as_array(),
        body["reasoning"]["effort"].as_str().filter(|effort| switchable(effort)),
    ) else {
        return Skipped("unsupported-request");
    };
    let given = |key: &str| body.get(key).is_some();
    if given("context_management") {
        return Skipped("cloud-compaction");
    }
    if given("multi_agent")
        || given("previous_response_id")
        || given("conversation")
        || body["reasoning"].get("mode").is_some_and(|mode| mode != "standard")
        || body["background"] == true
        || body.get("truncation").is_some_and(|value| value != "disabled")
        || input.iter().any(|item| {
            matches!(
                item["type"].as_str(),
                Some("configuration_update" | "agent_message" | "compaction" | "compaction_trigger")
            )
        })
    {
        return Skipped("incompatible-history");
    }
    if input.is_empty() || previous.is_none() && !fresh {
        return Skipped("unknown-window");
    }
    if previous.is_some_and(|state| !state.valid() || state.scope != scope) {
        return Skipped("changed-account-or-state");
    }
    if input.len() > ITEMS {
        return Skipped("history-limit");
    }
    let mut running = Sha256::new();
    let mut hashes = vec![format!("{:x}", running.clone().finalize())];
    let mut left = BYTES;
    for item in input {
        let Some(text) = bounded(item, left) else {
            return Skipped("history-limit");
        };
        left -= text.len();
        running.update(text);
        running.update("\n");
        hashes.push(format!("{:x}", running.clone().finalize()));
    }
    // The cache hint may differ in a fork without changing the prompt.
    let mut outer = serde_json::Map::new();
    for (key, value) in body.as_object().into_iter().flatten() {
        if !matches!(key.as_str(), "input" | "prompt_cache_key") {
            outer.insert(key.clone(), value.clone());
        }
    }
    let mut outer = Value::Object(outer);
    if let Some(reasoning) = outer["reasoning"].as_object_mut() {
        reasoning.remove("effort");
    }
    let Some(envelope) = bounded(&outer, left).map(hash) else {
        return Skipped("history-limit");
    };
    let unchanged = |offset: usize, hash: &String| hashes.get(offset) == Some(hash);
    if previous.is_some_and(|state| {
        state.envelope != envelope
            || !unchanged(state.last.offset, &state.last.hash)
            || !state.updates.iter().all(|update| unchanged(update.offset, &update.hash))
    }) {
        return Skipped("history-changed");
    }
    let baseline = previous.map_or(selected, |state| &state.baseline).to_owned();
    let mut updates = previous.map(|state| state.updates.clone()).unwrap_or_default();
    let last = Boundary { offset: input.len(), hash: hashes[input.len()].clone() };
    let effective = updates.last().map_or(&baseline, |update| &update.effort);
    if effective != selected {
        if previous.is_some_and(|state| state.last == last) {
            return Conflict;
        }
        let sent = previous.map_or(0, |state| state.last.offset);
        let taken = updates.last().map(|update| update.offset);
        let offset = (sent..input.len())
            .find(|&at| input[at]["role"] == "user")
            .filter(|&at| taken != Some(at))
            .unwrap_or(input.len());
        if taken == Some(offset) {
            return Skipped("adjacent-update");
        }
        updates.push(Update { offset, hash: hashes[offset].clone(), effort: selected.to_owned() });
    }
    if updates.len() > UPDATES {
        return Skipped("update-limit");
    }
    let mut output = Vec::with_capacity(input.len() + updates.len());
    let mut next = updates.iter().peekable();
    for offset in 0..=input.len() {
        if let Some(update) = next.next_if(|update| update.offset == offset) {
            output.push(json!({"type":"configuration_update","reasoning":{"effort":update.effort}}));
        }
        output.extend(input.get(offset).cloned());
    }
    let mut sent = body.clone();
    sent["input"] = Value::Array(output);
    sent["reasoning"]["effort"] = json!(baseline);
    let state =
        State { version: 1, scope: scope.to_owned(), envelope, baseline, updates, last };
    Done { body: sent, state }
}

/// The chat as its log holds it: how often earlier text was replaced, and, when
/// asked for, the messages the next request is made of.
pub type History = (u64, Option<Vec<Value>>);
type Histories = Box<dyn Fn(&str, bool) -> Option<History> + Send + Sync>;

#[derive(Default)]
pub(crate) struct Reasoning {
    histories: OnceLock<Histories>,
    /// What each chat sent last, for requests that end without an answer.
    sent: Mutex<HashMap<String, (State, Option<String>)>>,
    busy: Mutex<HashSet<String>>,
}

/// Message text as both the log and a request hold it. The system prompt is left
/// out: some models get it outside the messages, and `rewrite` compares it.
fn contents<'a>(rows: impl Iterator<Item = (&'a str, Vec<ContentBlock>)>) -> Option<String> {
    digest(&rows.filter(|(role, _)| *role != "system").collect::<Vec<_>>())
}
fn complete(logged: &[Value], messages: &[RequestMessage]) -> bool {
    let logged = logged.iter().map(|row| {
        let content = serde_json::from_value(row["content"].clone()).ok()?;
        Some((row["role"].as_str()?, content))
    });
    let Some(logged) = logged.collect::<Option<Vec<_>>>().and_then(|rows| contents(rows.into_iter()))
    else {
        return false;
    };
    contents(messages.iter().map(|m| (m.role(), m.content().to_vec()))) == Some(logged)
}

impl Reasoning {
    pub fn on_history(
        &self,
        read: impl Fn(&str, bool) -> Option<History> + Send + Sync + 'static,
    ) {
        let _ = self.histories.set(Box::new(read));
    }
    /// Forget what a chat sent, so a later switch back on starts clean.
    pub fn forget(&self, session: &str) {
        self.sent.lock().expect("reasoning poisoned").remove(session);
    }
    /// Prepare a chat's request for `account`. `None` leaves it as it is: the
    /// chat already has a request running, or its history cannot be trusted.
    pub fn begin(
        self: &Arc<Self>,
        options: &GenerateOptions,
        account: &str,
    ) -> Option<Request> {
        let session = options.session_id.clone().filter(|id| !id.is_empty())?;
        let (generation, _) = self.histories.get()?(&session, false)?;
        // A prompt suggestion repeats the chat's request with one more message.
        // It uses what the chat sent but must not hold up or replace it.
        let aside = options
            .messages
            .last()
            .and_then(RequestMessage::message)
            .is_some_and(|message| message.source().kind() == "prompt-suggestion");
        if !aside && !self.busy.lock().expect("reasoning poisoned").insert(session.clone()) {
            return None;
        }
        let window = (generation > 0).then(|| hash(format!("dsh-surface:{generation}")));
        let scope = hash(json!([account, options.model]).to_string());
        // From here on, dropping the request frees the chat.
        let mut request = Request {
            owner: self.clone(),
            session,
            aside,
            scope,
            window,
            previous: None,
            waiting: None,
            fresh: false,
            state: None,
            blocks: Vec::new(),
        };
        let latest = options.messages.iter().rev().find_map(|message| match message.message() {
            Some(Message::Assistant { source, content, .. }) => Some((source, content)),
            _ => None,
        });
        let saved = latest.and_then(|(source, content)| {
            let source = serde_json::to_value(source).ok()?;
            if source["provider"] != crate::provider::PROVIDER || source["model"] != options.model.as_str() {
                return None;
            }
            let saved: Saved = serde_json::from_value(source["replayState"]["response"][KEY].clone()).ok()?;
            (Some(&saved.content) == digest(content).as_ref() && saved.state.valid()).then_some(saved)
        });
        let known = saved.is_some();
        // Replaced history starts over from the effort in use now.
        request.previous = saved.filter(|saved| saved.window == request.window).map(|saved| saved.state);
        if latest.is_none() || known {
            let sent = self.sent.lock().expect("reasoning poisoned");
            request.waiting = sent
                .get(&request.session)
                .filter(|(state, window)| state.scope == request.scope && *window == request.window)
                .map(|(state, _)| state.clone());
        }
        if request.previous.is_none() {
            let logged = self.histories.get()?(&request.session, true)?.1;
            request.fresh = logged.is_some_and(|logged| complete(&logged, &options.messages));
        }
        Some(request)
    }
}

/// One request of a chat. Dropping it lets the chat send another.
pub(crate) struct Request {
    owner: Arc<Reasoning>,
    session: String,
    /// Not a request of the chat itself.
    aside: bool,
    scope: String,
    window: Option<String>,
    previous: Option<State>,
    waiting: Option<State>,
    fresh: bool,
    state: Option<State>,
    blocks: Vec<(f64, ContentBlock)>,
}
impl Drop for Request {
    fn drop(&mut self) {
        if !self.aside {
            self.owner.busy.lock().expect("reasoning poisoned").remove(&self.session);
        }
    }
}
impl Request {
    /// The body to send, or `None` when the same input already went out with
    /// another effort.
    pub fn prepare(&mut self, body: Value) -> Option<Value> {
        let mut result = match &self.waiting {
            Some(state) => rewrite(&body, &self.scope, Some(state), self.fresh),
            None => Rewritten::Skipped("unknown-window"),
        };
        if let Rewritten::Skipped(_) = result {
            result = rewrite(&body, &self.scope, self.previous.as_ref(), self.fresh);
        }
        match result {
            Rewritten::Skipped(_) => Some(body),
            Rewritten::Conflict => None,
            Rewritten::Done { body, .. } if self.aside => Some(body),
            Rewritten::Done { body, state } => {
                let mut sent = self.owner.sent.lock().expect("reasoning poisoned");
                // Only the retry of an unanswered request needs these.
                if sent.len() >= SESSIONS && !sent.contains_key(&self.session) {
                    sent.clear();
                }
                sent.insert(self.session.clone(), (state.clone(), self.window.clone()));
                self.state = Some(state);
                Some(body)
            }
        }
    }
    /// Store what was sent with the finished answer.
    pub fn observe(&mut self, chunk: &mut StreamChunk) {
        match chunk {
            StreamChunk::BlockEnd { index, block } => self.blocks.push((*index, block.clone())),
            StreamChunk::Finish {
                reason: FinishReason::Stop | FinishReason::ToolCalls,
                replay_state: Some(ReplayEnvelope { response, .. }),
            } => {
                self.blocks.sort_by(|a, b| a.0.total_cmp(&b.0));
                let blocks: Vec<_> = self.blocks.iter().map(|(_, block)| block).collect();
                if let (Some(state), Some(content)) = (self.state.take(), digest(&blocks)) {
                    let window = self.window.clone();
                    response[KEY] = json!(Saved { state, content, window });
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_llm_llm::units::u085b::message::create_assistant_message;

    fn user(text: &str) -> Value {
        json!({"role":"user","content":text})
    }
    fn body(input: &[Value], effort: &str) -> Value {
        json!({"model":"gpt-6.1-sol","input":input,"prompt_cache_key":"fixture",
            "reasoning":{"effort":effort,"summary":"concise"}})
    }
    fn scope() -> String {
        hash("synthetic-account-and-model")
    }
    fn done(body: &Value, previous: Option<&State>) -> (Value, State) {
        match rewrite(body, &scope(), previous, true) {
            Rewritten::Done { body, state } => (body, state),
            other => panic!("{other:?}"),
        }
    }
    fn skipped(body: &Value, scope: &str, previous: Option<&State>, fresh: bool) -> Skip {
        match rewrite(body, scope, previous, fresh) {
            Rewritten::Skipped(reason) => reason,
            other => panic!("{other:?}"),
        }
    }
    fn items(body: &Value) -> &[Value] {
        body["input"].as_array().unwrap()
    }
    fn efforts(body: &Value) -> Vec<&str> {
        items(body)
            .iter()
            .filter(|item| item["type"] == "configuration_update")
            .filter_map(|item| item["reasoning"]["effort"].as_str())
            .collect()
    }

    // tests/reasoning-updates.test.mjs:21-38
    #[test]
    fn earlier_input_stays_the_same_through_effort_changes() {
        let mut input = vec![user("first")];
        let (mut sent, mut state) = done(&body(&input, "medium"), None);
        for effort in ["high", "medium", "xhigh", "low", "max"] {
            input.push(json!({"type":"function_call_output","call_id":effort,"output":"fixture"}));
            let (next, after) = done(&body(&input, effort), Some(&state));
            assert_eq!(next["reasoning"], json!({"effort":"medium","summary":"concise"}));
            assert_eq!(next["prompt_cache_key"], "fixture");
            assert_eq!(items(&next)[..items(&sent).len()], *items(&sent));
            assert_eq!(items(&next).last().unwrap()["reasoning"]["effort"], effort);
            assert_eq!(done(&body(&input, effort), Some(&after)).0, next);
            (sent, state) = (next, after);
        }
        assert!(matches!(
            rewrite(&body(&input, "low"), &scope(), Some(&state), true),
            Rewritten::Conflict
        ));
        assert!(state.valid());
    }

    // tests/reasoning-updates.test.mjs:40-51
    #[test]
    fn a_change_is_placed_before_the_message_it_came_with() {
        let (_, first) = done(&body(&[user("first")], "medium"), None);
        let mut input =
            vec![user("first"), json!({"role":"assistant","content":"answer"}), user("second")];
        let (next, state) = done(&body(&input, "high"), Some(&first));
        assert_eq!(items(&next)[2]["type"], "configuration_update");
        let restored: State =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        assert_eq!(restored, state);
        input.push(user("branch"));
        let (branch, _) = done(&body(&input, "low"), Some(&restored));
        assert_eq!(items(&branch)[..items(&next).len()], *items(&next));
    }

    // tests/reasoning-updates.test.mjs:53-82
    #[test]
    fn unknown_or_changed_history_is_sent_as_it_is() {
        let first = body(&[user("first")], "medium");
        let (_, state) = done(&first, None);
        let mut changed = first.clone();
        changed["instructions"] = json!("changed");
        for (body, scope, previous, fresh, reason) in [
            (&first, scope(), None, false, "unknown-window"),
            (&body(&[user("edited")], "high"), scope(), Some(&state), true, "history-changed"),
            (&changed, scope(), Some(&state), true, "history-changed"),
            (&first, hash("another"), Some(&state), true, "changed-account-or-state"),
        ] {
            assert_eq!(skipped(body, &scope, previous, fresh), reason);
        }
        for (key, value) in [
            ("context_management", json!([])),
            ("multi_agent", json!(true)),
            ("truncation", json!("auto")),
            ("previous_response_id", json!("fixture")),
            ("conversation", json!("fixture")),
            ("background", json!(true)),
            ("reasoning", json!({"effort":"high","mode":"pro"})),
            ("reasoning", json!({"effort":"none"})),
        ] {
            let mut other = first.clone();
            other[key] = value;
            skipped(&other, &scope(), None, true);
        }
        for kind in ["configuration_update", "compaction", "compaction_trigger", "agent_message"] {
            skipped(&body(&[json!({"type":kind})], "medium"), &scope(), None, true);
        }
        let mut saved = json!(state);
        saved["unexpected"] = json!("private");
        assert!(serde_json::from_value::<State>(saved).is_err());
    }

    // tests/reasoning-updates.test.mjs:84-97
    #[test]
    fn limits_stop_pinning() {
        for input in [vec![user("x"); ITEMS + 1], vec![user(&"x".repeat(BYTES))]] {
            assert_eq!(skipped(&body(&input, "high"), &scope(), None, true), "history-limit");
        }
        let mut input = vec![user("x")];
        let (_, mut state) = done(&body(&input, "medium"), None);
        for i in 0..UPDATES {
            input.push(user(&i.to_string()));
            let effort = if i % 2 == 1 { "medium" } else { "high" };
            state = done(&body(&input, effort), Some(&state)).1;
        }
        input.push(user("limit"));
        assert_eq!(skipped(&body(&input, "high"), &scope(), Some(&state), true), "update-limit");
    }

    #[derive(Clone, Default)]
    struct Chat {
        generation: u64,
        rows: Vec<Value>,
    }
    struct Fixture {
        chat: Arc<Mutex<Chat>>,
        reasoning: Arc<Reasoning>,
    }
    impl Fixture {
        fn new() -> Self {
            let chat = Arc::<Mutex<Chat>>::default();
            let reasoning = Arc::new(Reasoning::default());
            let log = chat.clone();
            reasoning.on_history(move |_, all| {
                let chat = log.lock().unwrap();
                Some((chat.generation, all.then(|| chat.rows.clone())))
            });
            Self { chat, reasoning }
        }
        fn say(&self, text: &str) {
            self.chat.lock().unwrap().rows.push(
                json!({"role":"user","content":[{"type":"text","text":text}],"id":text,"source":{"kind":"user"}}),
            );
        }
        fn options(&self) -> GenerateOptions {
            let rows = self.chat.lock().unwrap().rows.clone();
            serde_json::from_value(json!({"provider":"openai-codex","model":"gpt-6.1-sol",
                "sessionId":"chat","messages":rows}))
            .unwrap()
        }
        /// The body one request sends, and whether its answer was kept.
        fn run(&self, effort: &str, answer: bool) -> Option<Value> {
            let options = self.options();
            let prefs = crate::request::Preferences::default();
            let mut options = options;
            options.reasoning_effort = Some(effort.into());
            let body = crate::request::body(&options, &prefs).unwrap();
            let mut request = self.reasoning.begin(&options, "account").unwrap();
            let sent = request.prepare(body)?;
            if answer {
                let block = ContentBlock::Text { text: "answer".into(), extra: Default::default() };
                let mut end = StreamChunk::BlockEnd { index: 0.0, block: block.clone() };
                let mut finish = StreamChunk::Finish {
                    reason: FinishReason::Stop,
                    replay_state: Some(ReplayEnvelope {
                        response: json!({"kind":"openai-codex","version":1}),
                        blocks: Some(vec![json!({"type":"text"})]),
                    }),
                };
                request.observe(&mut end);
                request.observe(&mut finish);
                let StreamChunk::Finish { replay_state: Some(replay), .. } = finish else { panic!() };
                let message = create_assistant_message(
                    vec![block],
                    "openai-codex",
                    "gpt-6.1-sol",
                    Some(json!(replay)),
                );
                self.chat.lock().unwrap().rows.push(json!(message));
            }
            Some(sent)
        }
    }

    // tests/subscription-reasoning.test.mjs:117-143,166-178
    #[test]
    fn a_chat_keeps_its_first_effort_and_survives_a_restart() {
        let chat = Fixture::new();
        chat.say("first");
        assert!(efforts(&chat.run("medium", true).unwrap()).is_empty());
        chat.say("second");
        let second = chat.run("high", true).unwrap();
        assert_eq!(second["reasoning"]["effort"], "medium");
        assert_eq!(efforts(&second), ["high"]);
        assert!(!second.to_string().contains(KEY));
        // A new process knows only the log.
        let resumed = Fixture::new();
        *resumed.chat.lock().unwrap() = chat.chat.lock().unwrap().clone();
        resumed.say("third");
        let third = resumed.run("low", true).unwrap();
        assert_eq!(third["reasoning"]["effort"], "medium");
        assert_eq!(efforts(&third), ["high", "low"]);
    }

    // tests/subscription-reasoning.test.mjs:63-100
    #[test]
    fn compaction_starts_over_from_the_effort_in_use() {
        let chat = Fixture::new();
        chat.say("first");
        chat.run("medium", true);
        {
            let mut log = chat.chat.lock().unwrap();
            log.rows.clear();
            log.generation = 1;
        }
        chat.say("summary");
        let next = chat.run("high", true).unwrap();
        assert_eq!(next["reasoning"]["effort"], "high");
        assert!(efforts(&next).is_empty());
        chat.say("after");
        let after = chat.run("low", true).unwrap();
        assert_eq!(after["reasoning"]["effort"], "high");
        assert_eq!(efforts(&after), ["low"]);
    }

    // tests/subscription-reasoning.test.mjs:145-160
    #[test]
    fn a_failed_request_keeps_its_effort_until_there_is_new_input() {
        let chat = Fixture::new();
        chat.say("first");
        assert!(chat.run("medium", false).is_some());
        assert!(chat.run("high", false).is_none(), "the same input must not change effort");
        assert!(chat.run("medium", true).is_some());
        chat.say("advance");
        assert_eq!(efforts(&chat.run("high", true).unwrap()), ["high"]);
    }

    // tests/subscription-reasoning.test.mjs:102-108,180-200
    #[test]
    fn edited_or_partial_history_is_not_trusted() {
        let chat = Fixture::new();
        chat.say("first");
        chat.run("medium", true);
        chat.chat.lock().unwrap().rows[1]["content"][0]["text"] = json!("edited");
        chat.say("next");
        let next = chat.run("high", false).unwrap();
        assert_eq!(next["reasoning"]["effort"], "high");
        assert!(efforts(&next).is_empty());
        // A request made of something else than the chat's own messages.
        let chat = Fixture::new();
        chat.say("first");
        let mut options = chat.options();
        chat.say("not in the request");
        options.reasoning_effort = Some("high".into());
        let mut request = chat.reasoning.begin(&options, "account").unwrap();
        request.prepare(body(&[user("first")], "high")).unwrap();
        assert!(request.state.is_none());
        // One request of a chat at a time.
        assert!(chat.reasoning.begin(&options, "account").is_none());
        let mut aside = json!(options);
        aside["messages"].as_array_mut().unwrap().push(json!({"role":"user","id":"aside",
            "content":[{"type":"text","text":"suggest"}],"source":{"kind":"prompt-suggestion"}}));
        let aside: GenerateOptions = serde_json::from_value(aside).unwrap();
        drop(chat.reasoning.begin(&aside, "account").unwrap());
        assert!(chat.reasoning.begin(&options, "account").is_none());
        drop(request);
        assert!(chat.reasoning.begin(&options, "account").is_some());
    }
}
