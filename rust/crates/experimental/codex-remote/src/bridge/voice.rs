//! Live voice in a conversation: what a call has DSH do, and what a call is
//! told of the conversation.
use super::*;
use crate::{
    host::Outgoing,
    rpc::{log, warn},
    voice::{
        Said, Side, Voice, Work,
        offer::Offer,
        questions::needs_screen,
        talk::NOTE_SOURCE,
    },
};
use std::sync::Weak;
use tokio::sync::mpsc;

/// How long a spoken request waits for the turn before it, and how often it looks.
const TURN: Duration = Duration::from_secs(600);
const LOOK: Duration = Duration::from_millis(500);
const ADMISSION: Duration = Duration::from_secs(30);

fn texts(message: &Value) -> String {
    let blocks = message["content"].as_array().into_iter().flatten().filter(|block| block["type"] == "text");
    let texts: Vec<&str> = blocks.filter_map(|block| block["text"].as_str()).collect();
    texts.join("\n").trim().to_owned()
}

/// The bridge a call works for, which owns the call.
pub(super) struct Worker(pub Weak<Core>);
impl Worker {
    fn bridge(&self) -> Result<Bridge, Fault> {
        self.0.upgrade().map(Bridge).ok_or_else(|| Fault::internal("DSH is closing"))
    }
}
#[async_trait]
impl Work for Worker {
    async fn delegate(&self, thread: &str, text: &str, said: Said) -> Result<(), Fault> {
        let bridge = self.bridge()?;
        let ends = Instant::now() + TURN;
        while bridge.state().busy(thread) && Instant::now() < ends {
            tokio::time::sleep(LOOK).await;
        }
        let (out, mut told) = mpsc::unbounded_channel();
        let listener = Phone::new("voice", None, out);
        let params = json!({ "threadId": thread, "input": [{ "type": "text", "text": text }] });
        let started = bridge.start_turn(&params, Some(&listener), None).await;
        if started.is_ok() {
            while let Some(Outgoing { message, .. }) = told.recv().await {
                let item = &message["params"]["item"];
                if message["method"] == "turn/completed" {
                    break;
                }
                if message["method"] == "item/completed"
                    && item["type"] == "agentMessage"
                    && let Some(text) = item["text"].as_str().filter(|text| !text.trim().is_empty())
                {
                    said(text);
                }
            }
        }
        listener.leave();
        bridge.forget(&listener);
        started.map(drop)
    }
    async fn queue(&self, thread: &str, text: &str, id: &str) -> Result<(), Fault> {
        let content = json!([{ "type": "text", "text": text }]);
        let request = json!({ "requestId": id, "sessionId": thread, "mode": "queue", "content": content });
        let bridge = self.bridge()?;
        let admitted = tokio::time::timeout(ADMISSION, bridge.dsh.call("session/prompt", request)).await;
        match admitted.map_err(|_| Fault::internal("DSH took too long"))?? {
            answer if answer["accepted"] == false => Err(Fault::internal("DSH rejected the message")),
            _ => Ok(()),
        }
    }
    async fn record(&self, thread: &str, text: &str, id: &str) -> bool {
        let Ok(bridge) = self.bridge() else { return false };
        let dsh = &bridge.dsh;
        if dsh.open(thread).await.is_err() {
            return false;
        }
        // A note neither wakes an agent nor comes between its steps.
        while dsh.working(thread) {
            dsh.idle(thread).await;
        }
        let Ok(held) = bridge.notes(thread).await else { return false };
        if !held.contains(id) {
            let content = json!([{ "type": "text", "text": text }]);
            let note = json!({ "id": id, "role": "user", "content": content, "source": { "kind": NOTE_SOURCE } });
            if !dsh.note(thread, note) {
                return false;
            }
        }
        // It is safe once written, even before the turn that reads it.
        dsh.flush(thread).await
    }
    async fn recorded(&self, thread: &str, ids: &[String]) -> Vec<String> {
        let Ok(bridge) = self.bridge() else { return vec![] };
        if bridge.dsh.open(thread).await.is_err() {
            return vec![];
        }
        let held = bridge.notes(thread).await.unwrap_or_default();
        let found: Vec<String> = ids.iter().filter(|id| held.contains(*id)).cloned().collect();
        if !found.is_empty() && bridge.dsh.flush(thread).await { found } else { vec![] }
    }
    async fn result(&self, thread: &str, message: &str) -> Option<String> {
        let conversation = self.bridge().ok()?.dsh.read(thread).await.ok()?;
        let found = conversation.messages.iter().find(|held| held["id"] == message && held["role"] == "assistant");
        found.map(texts)
    }
    async fn hangs_up(&self, text: &str) -> bool {
        match self.bridge() {
            Ok(bridge) => bridge.dsh.hangs_up(text).await,
            Err(_) => false,
        }
    }
}

/// A question that a call waits for while the screen shows it. Dropping it
/// unanswered tells the call that nobody waits any more.
pub struct Screen {
    voice: Voice,
    id: String,
    number: u64,
    answer: Option<Value>,
}
impl Screen {
    pub fn answered(mut self, answer: Option<&Value>) {
        self.answer = answer.cloned();
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        self.voice.answered_on_screen(&self.id, self.number, self.answer.as_ref());
    }
}

impl Bridge {
    /// The live voice of this DSH, when it has one.
    pub fn voice(&self) -> Option<&Voice> {
        self.voice.as_ref()
    }
    /// The notes a conversation has from its calls.
    async fn notes(&self, id: &str) -> Result<HashSet<String>, Fault> {
        let conversation = self.dsh.read(id).await?;
        let waiting = self.dsh.waiting(id);
        let notes = conversation.messages.iter().chain(&waiting).filter(|message| message["source"]["kind"] == NOTE_SOURCE);
        Ok(notes.filter_map(|message| message["id"].as_str().map(str::to_owned)).collect())
    }
    /// Join the call a phone has made. It is told when that is done, or why it
    /// was not.
    pub(super) fn join_voice(&self, params: &Value, phone: &Phone) -> Value {
        let (bridge, phone, params) = (self.clone(), phone.clone(), params.clone());
        let id = params["threadId"].as_str().unwrap_or("").to_owned();
        if self.voice.is_some() && !id.is_empty() {
            self.subscribe(&id, Some(&phone));
        }
        tokio::spawn(async move {
            let message = match &bridge.voice {
                Some(voice) => {
                    let joined = voice.start(&params, Side::Phone(phone.clone()), &CancellationToken::new()).await;
                    let Err(error) = joined else { return };
                    warn("live voice could not start", json!({ "threadId": id, "reason": error.message() }));
                    "Live voice could not connect to the voice service"
                }
                None => "Live voice is not available on this DSH",
            };
            // After the answer, which the phone waits for first.
            tokio::time::sleep(Duration::from_millis(50)).await;
            phone.notify("thread/realtime/error", json!({ "threadId": id, "message": message }));
            phone.notify("thread/realtime/closed", json!({ "threadId": id, "reason": "error" }));
        });
        json!({})
    }
    /// Make a call from this computer, and return the answer to its offer.
    pub async fn start_voice(&self, id: &str, offer: &Offer<'_>, stop: &CancellationToken) -> Result<String, Fault> {
        let voice = self.voice.as_ref().ok_or_else(|| Fault::internal("Voice is unavailable"))?;
        self.dsh.open(id).await?;
        let made = tokio::select! {
            biased;
            _ = stop.cancelled() => return Err(Fault::cancelled()),
            made = voice.make(id, offer) => made?,
        };
        let messages = self.dsh.read(id).await?.messages.clone();
        let params = json!({
            "threadId": id, "transport": { "type": "existingCall", "callId": made.call }, "version": "v3",
            "flushTranscriptTailOnSessionEnd": true, "hangUpOnGoodbye": true,
        });
        voice.start(&params, Side::Computer { messages, waiting: self.dsh.waiting(id) }, stop).await?;
        voice.works(id, self.dsh.working(id));
        log("voice call made", json!({ "threadId": id }));
        Ok(made.sdp)
    }
    /// Tell a call what the conversation's agent does, whoever asked it to.
    pub(super) fn voice_hears(&self, id: &str, event: &Event) {
        let Some(voice) = self.voice.as_ref().filter(|voice| voice.follows(id)) else { return };
        match event.kind {
            "turn/start" | "turn/end" => voice.works(id, event.kind == "turn/start"),
            "user/message" => {
                let source = &event.data["source"];
                if let Some(request) = source["rpcId"].as_str().filter(|_| source["kind"] == "user") {
                    voice.begins(id, request);
                }
            }
            "assistant/message" => {
                let Some(message) = event.message.as_ref().filter(|message| message["role"] == "assistant") else { return };
                let text = texts(message);
                let calls = message["content"].as_array().is_some_and(|all| all.iter().any(|block| block["type"] == "tool-call"));
                if !text.is_empty() {
                    let text = if calls { format!("[STATUS] {text}") } else { text };
                    voice.says(id, &text, message["id"].as_str());
                }
            }
            _ => {}
        }
    }
    /// Have a running call wait while the screen asks what cannot be answered
    /// aloud. `None` is a question that has nothing to do with a call.
    pub fn asks_on_screen(&self, id: &str, request: &Value) -> Option<Screen> {
        let voice = self.voice.as_ref().filter(|_| needs_screen(request))?;
        let number = voice.asks_on_screen(id)?;
        Some(Screen { voice: voice.clone(), id: id.into(), number, answer: None })
    }
    /// Put a question to the person in a call. `Err` leaves it to the phone
    /// that drives the turn, `Ok(None)` to DSH's own windows.
    pub(super) async fn ask_aloud(&self, id: &str, request: &Value) -> Result<Option<Value>, ()> {
        let voice = self.voice.as_ref().filter(|voice| voice.active(id)).ok_or(())?;
        if needs_screen(request) {
            return if voice.here(id) { Ok(None) } else { Err(()) };
        }
        voice.ask(id, request).await.map(Some).map_err(drop)
    }
}
