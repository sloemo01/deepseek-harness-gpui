//! The running calls. The phone or the window that makes a call carries its
//! sound; DSH joins beside it, hears what is said and what the voice wants done,
//! and gives back what the agent answers.
use super::{
    offer::{Made, Offer, make},
    questions::{Answer, Ask, DELIVERY, Questions, Taken},
    results::{Entry, Origin, Results, Told, valid},
    store::Store,
    talk::{self, Channel, Heard, Line, Openings, PIECE, append, bounded, first, goodbye, heard_as, pieces, promises_action},
};
use crate::{
    host::Phone,
    relay::{Credentials, Frame, Net, Socket},
    rpc::{Fault, clip, log, warn},
};
use async_trait::async_trait;
use futures::{
    FutureExt, SinkExt, StreamExt,
    future::{BoxFuture, Shared},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, sleep, timeout},
};
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

/// Where a call can be joined; the second is asked when the first refuses.
const PLACES: [&str; 2] = ["wss://api.openai.com/v1/live", "wss://realtime.chatgpt.com/v1/live"];
/// A call that was just made may not be there yet.
const RETRY: [Duration; 3] = [Duration::from_millis(100), Duration::from_millis(300), Duration::from_millis(800)];
const HANDSHAKE: Duration = Duration::from_secs(20);
/// How long a call that is to end may go on until the voice has finished.
const CLOSE: Duration = Duration::from_secs(20);
/// How long the voice has to hand a goodbye, or anything else, over itself.
const GOODBYE: Duration = Duration::from_millis(2500);
const HANDOVER: Duration = Duration::from_secs(3);
/// How quiet it must be before a result is mentioned.
const PAUSE: Duration = Duration::from_millis(1200);
/// How long the voice may take to begin an answer to the person.
const REPLY: Duration = Duration::from_secs(5);
const ANNOUNCEMENT: Duration = Duration::from_secs(15);
const JUDGEMENT: Duration = Duration::from_secs(6);
/// How long a request may wait for the final words it was made from, and how
/// long those words count for a request that comes after them.
const FINAL: Duration = Duration::from_secs(2);
const SAME_WORDS: Duration = Duration::from_secs(8);
/// How much of a call is kept, and shown.
const KEPT: usize = 200;
const SHOWN: usize = 12;
const RESULT: usize = 2000;

/// Hears each message of a turn.
pub type Said = Box<dyn Fn(&str) + Send + Sync>;
/// What a call needs of DSH.
#[async_trait]
pub trait Work: Send + Sync + 'static {
    /// Run a request as a turn of its own, and tell each message of it.
    async fn delegate(&self, thread: &str, text: &str, said: Said) -> Result<(), Fault>;
    /// Put a request in the conversation's queue, under this id.
    async fn queue(&self, thread: &str, text: &str, id: &str) -> Result<(), Fault>;
    /// Add a note to the conversation without starting a turn; whether it is
    /// safely there.
    async fn record(&self, thread: &str, text: &str, id: &str) -> bool;
    /// Which of these notes are safely there.
    async fn recorded(&self, thread: &str, ids: &[String]) -> Vec<String>;
    /// The text of one of the agent's messages.
    async fn result(&self, thread: &str, message: &str) -> Option<String>;
    /// Whether someone who says this wants to end the call.
    async fn hangs_up(&self, text: &str) -> bool;
}
/// Who makes the call.
pub enum Side {
    Phone(Phone),
    /// This computer, with the conversation's messages and those that wait for
    /// its agent.
    Computer { messages: Vec<Value>, waiting: Vec<Value> },
}
pub struct Setup {
    pub net: Arc<dyn Net>,
    pub user_agent: String,
    /// Where calls leave what a restart needs.
    pub folder: Option<PathBuf>,
}

/// Whether the call ends with what was just said.
type Ends = Shared<BoxFuture<'static, bool>>;
fn stays() -> Ends {
    futures::future::ready(false).boxed().shared()
}
struct Speech {
    number: u64,
    key: String,
    at: Instant,
    ends: Ends,
}
/// Words that are not final yet, and who waits for them.
type Unfinished = (oneshot::Sender<Ends>, Shared<oneshot::Receiver<Ends>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Timer {
    Close,
    Goodbye,
    Handover,
    Pause,
}
/// A result the voice was asked to mention.
struct Announcement {
    request: String,
    since: Instant,
    sound: bool,
    said: bool,
}
/// What was said in an earlier call that the conversation does not have.
struct Checkpoint {
    id: String,
    lines: Vec<Line>,
}

struct Call {
    thread: String,
    number: u64,
    /// The phone that made it; `None` is a call on this computer.
    phone: Option<Phone>,
    out: mpsc::UnboundedSender<Value>,
    /// Its requests, one after the other, and then what it leaves behind.
    jobs: mpsc::UnboundedSender<BoxFuture<'static, ()>>,
    openings: Openings,
    keeps: bool,
    hangs_up: bool,
    since: Instant,
    ticks: u64,
    timers: HashMap<Timer, u64>,
    /// Under which id the words of a call on this computer are kept.
    id: String,
    recovered: Option<Checkpoint>,
    tail: VecDeque<Line>,
    lines: VecDeque<Line>,
    questions: Questions,
    /// How many questions wait for an answer on the screen.
    screens: usize,
    closing: bool,
    /// Sound of the person has reached the service.
    heard: bool,
    working: bool,
    /// The request the agent works on.
    request: Option<String>,
    speaking: bool,
    awaits_reply: bool,
    replying: bool,
    /// The agent's last message ended with a question.
    awaits_answer: bool,
    unhandled: Vec<(String, Instant)>,
    farewell: Option<(String, Instant)>,
    handed: Option<Instant>,
    reply: Option<(String, Instant)>,
    last_user: Instant,
    last_sound: Option<Instant>,
    last_cut: Option<Instant>,
    unfinished: Option<Unfinished>,
    speech: Option<Speech>,
    announcement: Option<Announcement>,
    offered: VecDeque<String>,
}
impl Call {
    fn here(&self) -> bool {
        self.phone.is_none()
    }
    fn flow(&self, event: &str) {
        log("voice", json!({ "threadId": self.thread, "event": event, "ms": self.since.elapsed().as_millis() as u64 }));
    }
    fn tell(&self, method: &str, fields: Value) {
        if let Some(phone) = &self.phone {
            let mut params = fields;
            params["threadId"] = json!(self.thread);
            phone.notify(&format!("thread/realtime/{method}"), params);
        }
    }
    fn send(&self, message: Value) -> bool {
        self.out.send(message).is_ok()
    }
    /// For the request the agent works on, or the call as a whole.
    fn context(&self, text: &str, channel: Channel) -> bool {
        self.send(append(self.request.as_deref(), text, Some(channel.name())))
    }
    fn speak(&self, request: Option<&str>, text: &str) {
        if let Some(channel) = self.openings.channel(text) {
            for piece in pieces(text, PIECE) {
                self.send(append(request, piece, Some(channel.name())));
            }
        }
    }
    /// Give one of the agent's messages to the voice.
    fn answer(&mut self, request: Option<&str>, text: &str) {
        match self.openings.channel(text) {
            Some(Channel::Commentary) if self.here() => {
                self.send(append(None, text, Some("commentary")));
            }
            Some(Channel::Speakable) if self.here() => {
                self.offer(request, text);
            }
            channel => {
                if channel == Some(Channel::Speakable) {
                    self.awaits_answer = text.trim_end().ends_with(['?', '？']);
                }
                self.speak(request, text);
            }
        }
    }
    /// Give a result as background, without having it read out.
    fn offer(&self, request: Option<&str>, text: &str) -> bool {
        let text = text.trim();
        let excerpt = first(clip(text, RESULT), RESULT);
        if excerpt.is_empty() {
            return false;
        }
        let rest = if excerpt.len() == text.len() { "" } else { "\nSee the written answer for remaining details." };
        let header = "[BACKGROUND_RESULT] DSH posted this result in chat. Keep it as context until there is a pause.\n";
        let text = format!("{header}{excerpt}{rest}");
        self.flow("background result shared as context");
        pieces(&text, PIECE).into_iter().all(|piece| self.send(append(request, piece, Some("commentary"))))
    }
    fn failed(&mut self, request: Option<&str>, error: &Fault) {
        self.answer(request, &format!("[COMPLETE] I could not do that: {}", clip(error.message(), 160)));
    }
    fn cut(&mut self, results: &mut Results) {
        self.last_cut = Some(Instant::now());
        self.announced(results, false);
    }
    fn announced(&mut self, results: &mut Results, heard: bool) {
        let Some(held) = self.announcement.take() else { return };
        if heard {
            results.set(&self.thread, &held.request, Told::Heard);
        } else {
            results.give_up(&self.thread, &held.request, Told::Offered);
        }
    }
    fn quiet(&self) -> bool {
        let last = [Some(self.last_user), self.last_sound, self.last_cut].into_iter().flatten().max();
        !self.closing && !self.speaking && self.screens == 0 && !self.replying
            && (!self.awaits_reply || self.last_user.elapsed() >= REPLY)
            && last.is_none_or(|last| last.elapsed() >= PAUSE)
    }
    /// Whether the call ends with the words this request was made from. Words
    /// that are not final never end it.
    fn ends(&self, text: &str) -> Ends {
        if let Some((_, words)) = &self.unfinished {
            let words = words.clone();
            let ends = async move {
                match timeout(FINAL, words).await {
                    Ok(Ok(ends)) => ends.await,
                    _ => false,
                }
            };
            return ends.boxed().shared();
        }
        let same = self.speech.as_ref().filter(|held| held.at.elapsed() < SAME_WORDS && held.key == heard_as(text));
        same.map_or_else(stays, |held| held.ends.clone())
    }
}

#[derive(Default)]
struct State {
    calls: HashMap<String, Call>,
    starts: HashMap<String, (u64, CancellationToken)>,
    /// Notes of calls that just ended and may not be in their conversations.
    saving: HashMap<String, Vec<(u64, String)>>,
    results: Results,
    count: u64,
}
impl State {
    fn call(&mut self, thread: &str, number: u64) -> Option<(&mut Call, &mut Results)> {
        let call = self.calls.get_mut(thread).filter(|call| call.number == number)?;
        Some((call, &mut self.results))
    }
}

struct Inner {
    net: Arc<dyn Net>,
    work: Arc<dyn Work>,
    user_agent: String,
    words: Option<Arc<Store>>,
    state: Mutex<State>,
}
/// Every live call, at most one for each conversation. Clones share them.
#[derive(Clone)]
pub struct Voice(Arc<Inner>);

fn kept(value: &Value) -> bool {
    let id = |value: &Value| value.as_str().is_some_and(|id| Uuid::parse_str(id).is_ok());
    let entry = |entry: &Value| {
        let text = entry["text"].as_str().is_some_and(|text| !text.is_empty() && clip(text, talk::REQUEST).len() == text.len());
        id(&entry["callId"]) && matches!(entry["role"].as_str(), Some("user" | "assistant")) && text
    };
    let entries = value["entries"].as_array().filter(|entries| !entries.is_empty() && entries.len() <= KEPT);
    id(&value["id"]) && entries.is_some_and(|entries| entries.iter().all(entry))
}
fn last(mut lines: Vec<Line>) -> Vec<Line> {
    lines.drain(..lines.len().saturating_sub(KEPT));
    lines
}

impl Voice {
    pub fn new(setup: Setup, work: Arc<dyn Work>) -> Self {
        let store = |name: &str, valid| setup.folder.as_ref().map(|folder| Arc::new(Store::new(folder.join(name), valid)));
        let results = Results::new(store("voice-results", valid));
        Self(Arc::new(Inner {
            words: store("voice-transcript-recovery", kept),
            net: setup.net,
            work,
            user_agent: setup.user_agent,
            state: Mutex::new(State { results, ..State::default() }),
        }))
    }
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Make a call for a conversation, which [`Voice::start`] then joins.
    pub async fn make(&self, thread: &str, offer: &Offer<'_>) -> Result<Made, Fault> {
        make(self.0.net.as_ref(), &self.0.user_agent, thread, offer).await
    }
    /// Join a call that was already made, as `params` of the phone protocol's
    /// `thread/realtime/start` describe it. A call that this conversation has
    /// ends first.
    pub async fn start(&self, params: &Value, side: Side, stop: &CancellationToken) -> Result<(), Fault> {
        let thread = params["threadId"].as_str().filter(|id| !id.is_empty());
        let thread = thread.ok_or_else(|| Fault::invalid("The voice start has no thread"))?;
        let transport = &params["transport"];
        let id = transport["callId"].as_str().filter(|id| transport["type"] == "existingCall" && !id.is_empty());
        let id = id.ok_or_else(|| Fault::invalid("Live voice needs a call the phone has already set up"))?;
        self.end_for(thread, "replaced");
        let (number, pending) = {
            let mut state = self.state();
            state.count += 1;
            let held = (state.count, stop.child_token());
            state.starts.insert(thread.into(), held.clone());
            held
        };
        let opened = tokio::select! {
            biased;
            _ = pending.cancelled() => Err(Fault::cancelled()),
            opened = self.open(thread, id, params, matches!(side, Side::Computer { .. })) => opened,
        };
        let mut guard = self.state();
        let state = &mut *guard;
        if state.starts.get(thread).is_none_or(|(held, _)| *held != number) {
            return Err(Fault::cancelled());
        }
        state.starts.remove(thread);
        let (socket, recovered) = opened?;
        let (out, sending) = mpsc::unbounded_channel();
        let (jobs, mut queue) = mpsc::unbounded_channel::<BoxFuture<'static, ()>>();
        tokio::spawn(async move {
            while let Some(job) = queue.recv().await {
                job.await;
            }
        });
        tokio::spawn(self.clone().carry(thread.to_owned(), number, socket, sending));
        let (phone, context) = match side {
            Side::Phone(phone) => (Some(phone), String::new()),
            Side::Computer { messages, waiting } => {
                let mut notes: Vec<String> =
                    state.saving.get(thread).into_iter().flatten().map(|(_, text)| text.clone()).collect();
                notes.extend(recovered.as_ref().map(|held| talk::recent(&held.lines)));
                (None, talk::background(&messages, &waiting, &notes))
            }
        };
        let now = Instant::now();
        let mut call = Call {
            thread: thread.into(), number, out, jobs, recovered,
            openings: Openings::read(&params["codexResponseHandoffChannelPrefixes"]),
            keeps: params["flushTranscriptTailOnSessionEnd"] != false,
            hangs_up: phone.is_none() || params["hangUpOnGoodbye"] == true,
            phone, since: now, ticks: 0, timers: HashMap::new(), id: Uuid::new_v4().to_string(),
            tail: VecDeque::new(), lines: VecDeque::new(), questions: Questions::default(), screens: 0, closing: false,
            heard: false, working: false, request: None, speaking: false, awaits_reply: false, replying: false,
            awaits_answer: false, unhandled: vec![], farewell: None, handed: None, reply: None, last_user: now,
            last_sound: None, last_cut: None, unfinished: None, speech: None, announcement: None, offered: VecDeque::new(),
        };
        call.flow("call connected");
        for piece in pieces(&context, PIECE) {
            call.send(append(None, piece, Some("commentary")));
        }
        let version = params["version"].as_str().unwrap_or("v3");
        call.tell("started", json!({ "version": version, "realtimeSessionId": params["realtimeSessionId"] }));
        self.plan(&mut call);
        state.calls.insert(thread.into(), call);
        Ok(())
    }
    async fn open(&self, thread: &str, id: &str, params: &Value, here: bool) -> Result<(Socket, Option<Checkpoint>), Fault> {
        let mut recovered = None;
        if here {
            let store = self.state().results.store.clone();
            if let Some(store) = store
                && let Some(value) = store.load(thread).await
            {
                self.state().results.restore(thread, &value);
            }
            if params["flushTranscriptTailOnSessionEnd"] != false {
                recovered = self.recover(thread).await;
            }
        }
        let signed_out = || Fault::internal("ChatGPT subscription is not signed in");
        let Credentials { access, account } = self.0.net.credentials().await.ok_or_else(signed_out)?;
        let mut headers = vec![
            ("authorization", format!("Bearer {access}")),
            ("chatgpt-account-id", account),
            ("openai-alpha", "quicksilver=v2".into()),
            ("user-agent", self.0.user_agent.clone()),
        ];
        for (name, key) in [("x-session-id", "realtimeSessionId"), ("voice-session-id", "voiceSessionId")] {
            headers.extend(params[key].as_str().map(|value| (name, value.to_owned())));
        }
        Ok((self.join(id, &headers).await?, recovered))
    }
    async fn join(&self, id: &str, headers: &[(&'static str, String)]) -> Result<Socket, Fault> {
        let mut last = Fault::internal("No voice endpoint answered");
        for place in PLACES {
            let mut url = Url::parse(place).expect("a fixed address");
            if let Ok(mut path) = url.path_segments_mut() {
                path.push(id);
            }
            let mut waits = RETRY.into_iter();
            loop {
                let refused = match timeout(HANDSHAKE, self.0.net.connect(url.clone(), headers.to_vec())).await {
                    Ok(Ok(socket)) => return Ok(socket),
                    Ok(Err(refused)) => Some(refused),
                    Err(_) => None,
                };
                let status = refused.as_ref().and_then(|refused| refused.status);
                let why = refused.map_or_else(|| "The voice service did not answer".into(), |refused| refused.message);
                last = Fault::internal(clip(&why, 200));
                match waits.next().filter(|_| status == Some(404)) {
                    Some(wait) => sleep(wait).await,
                    None => {
                        warn("voice call not joined", json!({ "status": status }));
                        break;
                    }
                }
            }
        }
        Err(last)
    }
    /// What an earlier call left behind that its conversation does not have.
    async fn recover(&self, thread: &str) -> Option<Checkpoint> {
        let store = self.0.words.as_ref()?;
        let value = store.load(thread).await?;
        let id = value["id"].as_str()?.to_owned();
        let lines = value["entries"].as_array()?.iter().map(|entry| Line {
            call: entry["callId"].as_str().unwrap_or("").into(),
            user: entry["role"] == "user",
            text: entry["text"].as_str().unwrap_or("").into(),
        });
        let lines = self.missing(thread, lines.collect()).await;
        if lines.is_empty() {
            store.remove(thread, &id);
            return None;
        }
        Some(Checkpoint { id, lines })
    }
    async fn missing(&self, thread: &str, mut lines: Vec<Line>) -> Vec<Line> {
        let mut ids: Vec<String> = lines.iter().map(|line| line.call.clone()).collect();
        ids.dedup();
        let recorded = self.0.work.recorded(thread, &ids).await;
        lines.retain(|line| !recorded.contains(&line.call));
        lines
    }

    async fn carry(self, thread: String, number: u64, mut socket: Socket, mut sending: mpsc::UnboundedReceiver<Value>) {
        loop {
            tokio::select! {
                message = sending.recv() => {
                    let Some(message) = message else { return drop(socket.out.close().await) };
                    if socket.out.send(Frame::Text(message.to_string())).await.is_err() {
                        break;
                    }
                }
                frame = socket.frames.next() => match frame {
                    Some(Ok(Frame::Text(text))) => {
                        if let Ok(value) = serde_json::from_str(&text) {
                            self.hear(&thread, number, &value);
                        }
                    }
                    Some(Ok(_)) => {}
                    Some(Err(_)) | None => break,
                },
            }
        }
        let mut state = self.state();
        if state.call(&thread, number).is_some() {
            self.end(&mut state, &thread, "transportClosed");
        }
    }

    fn after(&self, call: &mut Call, timer: Timer, wait: Duration) {
        call.ticks += 1;
        call.timers.insert(timer, call.ticks);
        let (voice, thread, number, tick) = (self.clone(), call.thread.clone(), call.number, call.ticks);
        tokio::spawn(async move {
            sleep(wait).await;
            voice.due(&thread, number, timer, tick);
        });
    }
    /// A timer that was set again, or cleared, in the meantime does nothing.
    fn due(&self, thread: &str, number: u64, timer: Timer, tick: u64) {
        let mut state = self.state();
        let Some((call, results)) = state.call(thread, number) else { return };
        if call.timers.get(&timer) != Some(&tick) {
            return;
        }
        call.timers.remove(&timer);
        match timer {
            Timer::Close => {
                self.end(&mut state, thread, "requested");
            }
            Timer::Pause => self.deliver(call, results),
            Timer::Goodbye => {
                let Some((text, at)) = call.farewell.take() else { return };
                // The voice may hand it over just before the words are final.
                if call.handed.is_none_or(|handed| handed + Duration::from_secs(4) <= at) {
                    self.request(call, &text, None);
                }
            }
            Timer::Handover => {
                let said = std::mem::take(&mut call.unhandled);
                let Some(since) = said.first().map(|(_, at)| *at) else { return };
                if call.handed.is_some_and(|handed| handed >= since) {
                    return;
                }
                let promised = call.reply.as_ref().is_some_and(|(text, at)| *at >= since && promises_action(text));
                if call.awaits_answer || promised {
                    call.awaits_answer = false;
                    call.flow("the host handed over what was said");
                    let text = said.into_iter().map(|(text, _)| text).collect::<Vec<_>>().join(" ");
                    self.request(call, &text, None);
                }
            }
        }
    }

    /// Mention a finished result at the next pause.
    fn plan(&self, call: &mut Call) {
        if call.here() && !call.closing && !call.speaking && call.screens == 0 {
            self.after(call, Timer::Pause, PAUSE);
        }
    }
    fn deliver(&self, call: &mut Call, results: &mut Results) {
        if call.speaking || call.screens > 0 {
            return;
        }
        if let Some(held) = &call.announcement {
            let heard = held.sound && held.said && call.quiet();
            if !heard && held.since.elapsed() < ANNOUNCEMENT {
                return self.plan(call);
            }
            call.announced(results, heard);
        }
        let Some(entry) = results.next(&call.thread) else { return };
        if !call.quiet() {
            return self.plan(call);
        }
        if call.offered.contains(&entry.request) {
            return self.announce(call, results, entry);
        }
        let (voice, thread, number) = (self.clone(), call.thread.clone(), call.number);
        tokio::spawn(async move {
            let text = voice.0.work.result(&thread, &entry.message).await.filter(|text| !text.trim().is_empty());
            let mut state = voice.state();
            let Some((call, results)) = state.call(&thread, number) else { return };
            if !call.quiet() || call.announcement.is_some() {
                return voice.plan(call);
            }
            let Some(text) = text else {
                results.set(&thread, &entry.request, Told::Screen);
                return voice.plan(call);
            };
            if !voice.offer(call, results, &entry, None, &text) {
                results.set(&thread, &entry.request, Told::Announcing);
                results.give_up(&thread, &entry.request, Told::Pending);
                return voice.plan(call);
            }
            voice.announce(call, results, entry);
        });
    }
    fn offer(&self, call: &mut Call, results: &mut Results, entry: &Entry, request: Option<&str>, text: &str) -> bool {
        if !call.offer(request, text) {
            return false;
        }
        call.offered.push_back(entry.request.clone());
        if call.offered.len() > 16 {
            call.offered.pop_front();
        }
        results.set(&call.thread, &entry.request, Told::Offered);
        true
    }
    fn announce(&self, call: &mut Call, results: &mut Results, entry: Entry) {
        results.set(&call.thread, &entry.request, Told::Announcing);
        call.announcement = Some(Announcement { request: entry.request, since: Instant::now(), sound: false, said: false });
        let text = "[BACKGROUND_RESULT_READY] At this natural pause, briefly tell the user in their current language that the background result is ready. Give at most one sentence about the result. If you already mentioned it, stay silent.";
        if !call.send(append(None, text, Some("speakable"))) {
            call.announced(results, false);
        }
        self.plan(call);
    }

    /// Take a request of the voice, or one DSH made of what was said.
    fn request(&self, call: &mut Call, input: &str, request: Option<String>) {
        let text = bounded(input).trim().to_owned();
        if text.is_empty() {
            return;
        }
        let screen = call.screens > 0;
        let question = screen || !matches!(call.questions.hear(input, true), Taken::No);
        let (voice, thread, number) = (self.clone(), call.thread.clone(), call.number);
        if !call.here() {
            if !question {
                let _ = call.jobs.send(voice.run(thread, number, text, request).boxed());
            }
            return;
        }
        if call.closing {
            return;
        }
        let ends = call.ends(&text);
        let job = async move {
            if ends.await {
                return;
            }
            if question {
                if screen && let Some((call, _)) = voice.state().call(&thread, number) {
                    let text = "[SCREEN_CHOICE] The request was not queued because a question is waiting on screen. Let the user know they can continue after answering it.";
                    call.send(append(None, text, Some("commentary")));
                }
                return;
            }
            voice.queue(&thread, number, &text, request).await;
        };
        let _ = call.jobs.send(job.boxed());
    }
    /// A phone's request, as a turn of its own.
    async fn run(self, thread: String, number: u64, text: String, request: Option<String>) {
        match self.state().call(&thread, number) {
            Some((call, _)) => (call.working, call.request) = (true, request.clone()),
            None => return,
        }
        let (voice, id, to) = (self.clone(), thread.clone(), request.clone());
        let said = move |text: &str| {
            if let Some((call, _)) = voice.state().call(&id, number) {
                call.answer(to.as_deref(), text);
            }
        };
        let done = self.0.work.delegate(&thread, &text, Box::new(said)).await;
        let mut state = self.state();
        let Some((call, _)) = state.call(&thread, number) else { return };
        if let Err(error) = done {
            warn("voice request not taken", json!({ "threadId": thread, "code": error.code() }));
            call.failed(request.as_deref(), &error);
        }
        (call.working, call.request) = (false, None);
    }
    /// A request of a call on this computer, in the conversation's own queue.
    async fn queue(&self, thread: &str, number: u64, text: &str, request: Option<String>) {
        let id = Uuid::new_v4().to_string();
        self.state().results.queue(thread, &id, Origin { call: number, request: request.clone() });
        let done = self.0.work.queue(thread, text, &id).await;
        let mut state = self.state();
        if done.is_err() {
            state.results.unqueue(thread, &id);
        }
        let Some((call, results)) = state.call(thread, number) else { return };
        match done {
            Ok(()) => {
                if results.queued(thread, &id) {
                    call.speak(request.as_deref(), "[STATUS] DSH accepted this request into its task queue.");
                }
            }
            Err(error) => {
                warn("voice request not taken", json!({ "threadId": thread, "code": error.code() }));
                call.failed(request.as_deref(), &error);
            }
        }
    }

    fn hear(&self, thread: &str, number: u64, value: &Value) {
        let mut state = self.state();
        let Some((call, results)) = state.call(thread, number) else { return };
        let sound = |key: &str| value[key].as_str().is_some_and(|sound| !sound.is_empty());
        match value["type"].as_str() {
            Some("session.input_audio.append") if sound("audio") => call.heard = true,
            Some("session.output_audio.delta" | "output_audio.delta") if sound("delta") || sound("audio") => {
                call.last_sound = Some(Instant::now());
                if let Some(held) = &mut call.announcement {
                    held.sound = true;
                }
            }
            _ => {}
        }
        match talk::read(value) {
            None => {}
            Some(Heard::Error(message)) => {
                warn("the voice service reported an error", json!({ "threadId": thread }));
                call.tell("error", json!({ "message": message }));
            }
            Some(Heard::Request { text, .. }) if text.is_empty() => {}
            Some(Heard::Request { id, text }) => {
                call.flow("voice requested background work");
                call.farewell = None;
                call.unhandled.clear();
                call.timers.retain(|timer, _| !matches!(timer, Timer::Goodbye | Timer::Handover));
                call.handed = Some(Instant::now());
                call.awaits_answer = false;
                self.request(call, &text, Some(id));
            }
            Some(Heard::Delta { user, text }) => {
                if user && !call.speaking {
                    call.cut(results);
                    self.plan(call);
                    call.speaking = true;
                    if call.here() {
                        let (tell, told) = oneshot::channel();
                        (call.speech, call.unfinished) = (None, Some((tell, told.shared())));
                    }
                } else if !user && !text.trim().is_empty() {
                    call.questions.voice(&text);
                    call.replying |= std::mem::take(&mut call.awaits_reply);
                }
                call.tell("transcript/delta", json!({ "role": talk::role(user), "delta": text }));
            }
            Some(Heard::Done { user, text }) => self.said(call, user, &text),
        }
    }
    /// Someone has finished speaking.
    fn said(&self, call: &mut Call, user: bool, text: &str) {
        let (spoken, now) = (text.trim(), Instant::now());
        if !spoken.is_empty() {
            let line = |text: &str| Line { call: call.id.clone(), user, text: text.into() };
            call.tail.push_back(line(&bounded(text)));
            call.lines.push_back(line(clip(text, 400)));
            if call.tail.len() > KEPT {
                call.tail.pop_front();
            }
            if call.lines.len() > SHOWN {
                call.lines.pop_front();
            }
            self.keep(call);
        }
        call.tell("transcript/done", json!({ "role": talk::role(user), "text": text }));
        if !user {
            (call.replying, call.awaits_reply) = (false, false);
            if !spoken.is_empty() {
                call.announcement.iter_mut().for_each(|held| held.said = true);
                call.reply = Some((text.into(), now));
                call.questions.voice(text);
            }
            return self.plan(call);
        }
        (call.speaking, call.last_user) = (false, now);
        call.awaits_reply |= !spoken.is_empty();
        let ends = call.here().then(|| self.judge(call, spoken));
        self.plan(call);
        if spoken.is_empty() {
            return;
        }
        // The voice cannot hang up, and does not always hand a goodbye over.
        // The agent is asked then, which has the tool to end the call.
        if !call.here() && call.hangs_up && goodbye(text) {
            call.farewell = Some((spoken.into(), now));
            return self.after(call, Timer::Goodbye, GOODBYE);
        }
        if call.screens > 0 {
            return;
        }
        if let (Some(ends), Some(place)) = (ends, call.questions.place()) {
            let (voice, thread, number, text) = (self.clone(), call.thread.clone(), call.number, spoken.to_owned());
            tokio::spawn(async move {
                if !ends.await && let Some((call, _)) = voice.state().call(&thread, number) {
                    let taken = call.questions.hear_for(place, &text);
                    voice.taken(call, taken);
                }
            });
            return;
        }
        let taken = call.questions.hear(spoken, false);
        if !self.taken(call, taken) {
            // What the voice neither answers nor hands over would be lost.
            call.unhandled.push((spoken.into(), now));
            self.after(call, Timer::Handover, HANDOVER);
        }
    }
    /// Keep what was said until the conversation has it.
    fn keep(&self, call: &Call) {
        let Some(store) = self.0.words.as_ref().filter(|_| call.here() && call.keeps) else { return };
        let earlier = call.recovered.iter().flat_map(|held| &held.lines);
        let lines = last(earlier.chain(&call.tail).cloned().collect());
        let entries = lines.iter().map(|line| json!({ "callId": line.call, "role": line.role(), "text": line.text }));
        store.save(&call.thread, json!({ "id": call.id, "entries": entries.collect::<Vec<_>>() }));
    }
    /// Whether these final words end the call, which they then do.
    fn judge(&self, call: &mut Call, text: &str) -> Ends {
        let turn = call.ticks + 1;
        call.ticks = turn;
        let ends = if text.is_empty() {
            stays()
        } else {
            let (voice, thread, number, words) = (self.clone(), call.thread.clone(), call.number, text.to_owned());
            let judged = tokio::spawn(async move {
                let ends = timeout(JUDGEMENT, voice.0.work.hangs_up(&words)).await.unwrap_or(false);
                if ends {
                    let mut state = voice.state();
                    let latest = state.call(&thread, number).and_then(|(call, _)| call.speech.as_ref());
                    if latest.is_some_and(|speech| speech.number == turn) {
                        voice.end(&mut state, &thread, "spoken-hangup");
                    }
                }
                ends
            });
            async move { judged.await.unwrap_or(false) }.boxed().shared()
        };
        call.speech = Some(Speech { number: turn, key: heard_as(text), at: Instant::now(), ends: ends.clone() });
        if let Some((tell, _)) = call.unfinished.take() {
            let _ = tell.send(ends.clone());
        }
        ends
    }

    /// Put a question to the voice.
    fn put(&self, call: &mut Call, ask: Ask) {
        let text = format!("[QUESTION] Ask this question aloud, then wait for the user's words.\n{}", ask.text);
        if text.len() > PIECE || !call.context(&text, Channel::Speakable) {
            return call.questions.fail("Could not send the question to the voice service");
        }
        let (voice, thread, number) = (self.clone(), call.thread.clone(), call.number);
        tokio::spawn(async move {
            sleep(DELIVERY).await;
            if let Some((call, _)) = voice.state().call(&thread, number) {
                call.questions.late(ask.turn);
            }
        });
    }
    /// Go on after an answer; whether what was said was one.
    fn taken(&self, call: &mut Call, taken: Taken) -> bool {
        match taken {
            Taken::No => return false,
            Taken::Yes => {}
            Taken::Next(ask) => self.put(call, ask),
        }
        true
    }
    /// Ask a question of the agent aloud. An error leaves it to the screen.
    pub async fn ask(&self, thread: &str, request: &Value) -> Answer {
        let none = || Fault::internal("No voice call is active");
        let answer = {
            let mut state = self.state();
            let call = state.calls.get_mut(thread).ok_or_else(none)?;
            let (ask, answer) = call.questions.open(request)?;
            self.put(call, ask);
            answer
        };
        answer.await.map_err(|_| none())?
    }
    /// A question is being asked on the screen. Returns what
    /// [`Voice::answered_on_screen`] takes.
    pub fn asks_on_screen(&self, thread: &str) -> Option<u64> {
        let mut state = self.state();
        let State { calls, results, .. } = &mut *state;
        let call = calls.get_mut(thread)?;
        if call.screens == 0 {
            call.cut(results);
            call.unhandled.clear();
            call.timers.remove(&Timer::Handover);
            call.awaits_answer = false;
            call.flow("screen answer awaited");
            call.context("[SCREEN_CHOICE] The task is waiting for a choice in the chat. Briefly tell the user once to choose on the screen, in their current language. Do not read the options or request a spoken answer.", Channel::Speakable);
        }
        call.screens += 1;
        Some(call.number)
    }
    pub fn answered_on_screen(&self, thread: &str, number: u64, answer: Option<&Value>) {
        let mut state = self.state();
        let Some((call, _)) = state.call(thread, number) else { return };
        call.screens = call.screens.saturating_sub(1);
        if call.screens > 0 {
            return;
        }
        let answers = answer.and_then(|answer| answer["answers"].as_array()).into_iter().flatten();
        let chosen = answers.flat_map(|one| one["selected"].as_array().into_iter().flatten());
        let chosen: Vec<&str> = chosen.filter_map(Value::as_str).collect();
        let text = if chosen.is_empty() {
            "[STATUS] The question is no longer waiting for a screen answer.".into()
        } else {
            format!("[STATUS] The user chose on screen: {}. The task can continue.", json!(chosen))
        };
        for piece in pieces(&text, PIECE) {
            call.context(piece, Channel::Commentary);
        }
        self.plan(call);
    }

    fn end_for(&self, thread: &str, reason: &str) -> bool {
        let mut state = self.state();
        let starting = state.starts.remove(thread);
        if let Some((_, stop)) = &starting {
            stop.cancel();
        }
        self.end(&mut state, thread, reason) || starting.is_some()
    }
    fn end(&self, state: &mut State, thread: &str, reason: &str) -> bool {
        let Some(mut call) = state.calls.remove(thread) else { return false };
        call.flow("call closed");
        call.announced(&mut state.results, false);
        call.questions.fail("Voice question connection closed");
        self.leave(state, &mut call);
        call.send(talk::close());
        call.tell("closed", json!({ "reason": reason }));
        true
    }
    /// What was said becomes part of the conversation. A call on this computer
    /// leaves a note; a phone's call hands it to the agent to wrap up.
    fn leave(&self, state: &mut State, call: &mut Call) {
        if !call.keeps || call.tail.is_empty() && call.recovered.is_none() {
            return;
        }
        let said: Vec<Line> = call.tail.drain(..).collect();
        let (voice, thread) = (self.clone(), call.thread.clone());
        if !call.here() {
            let job = async move {
                if voice.0.work.delegate(&thread, &talk::record(&said), Box::new(|_| {})).await.is_err() {
                    warn("voice transcript not saved", json!({ "threadId": thread }));
                }
            };
            return drop(call.jobs.send(job.boxed()));
        }
        let (number, id, recovered) = (call.number, call.id.clone(), call.recovered.take());
        let earlier = recovered.iter().flat_map(|held| held.lines.clone());
        let note = talk::recent(&last(earlier.chain(said.iter().cloned()).collect()));
        let saving = state.saving.entry(thread.clone()).or_default();
        saving.push((number, note));
        if saving.len() > 2 {
            saving.remove(0);
        }
        let job = async move {
            voice.save(&thread, &id, recovered, said).await;
            let mut state = voice.state();
            if let Some(saving) = state.saving.get_mut(&thread) {
                saving.retain(|(held, _)| *held != number);
                if saving.is_empty() {
                    state.saving.remove(&thread);
                }
            }
        };
        let _ = call.jobs.send(job.boxed());
    }
    async fn save(&self, thread: &str, id: &str, recovered: Option<Checkpoint>, said: Vec<Line>) {
        let (earlier, mut held) = recovered.map_or_else(Default::default, |held| (held.lines, vec![held.id]));
        held.insert(0, id.to_owned());
        let mut lines = if earlier.is_empty() { earlier } else { self.missing(thread, earlier).await };
        lines.extend(said);
        let mut calls: Vec<Vec<Line>> = vec![];
        for line in last(lines) {
            match calls.iter_mut().find(|lines| lines[0].call == line.call) {
                Some(lines) => lines.push(line),
                None => calls.push(vec![line]),
            }
        }
        for lines in calls {
            if !self.0.work.record(thread, &talk::note(&lines), &lines[0].call).await {
                return warn("voice transcript not saved", json!({ "threadId": thread }));
            }
        }
        if let Some(store) = &self.0.words {
            held.iter().for_each(|id| store.remove(thread, id));
        }
    }

    pub fn stop(&self, thread: &str) -> bool {
        self.end_for(thread, "requested")
    }
    pub fn stop_all(&self) {
        let threads: Vec<String> = {
            let state = self.state();
            state.calls.keys().chain(state.starts.keys()).cloned().collect()
        };
        for thread in threads {
            self.end_for(&thread, "shutdown");
        }
    }
    /// End the calls made on this computer.
    pub fn stop_here(&self) {
        let threads: Vec<String> =
            self.state().calls.values().filter(|call| call.here()).map(|call| call.thread.clone()).collect();
        for thread in threads {
            self.end_for(&thread, "shutdown");
        }
    }
    /// End the call once the voice has finished speaking, which whoever makes
    /// the call can hear.
    pub fn finish(&self, thread: &str) -> bool {
        let mut state = self.state();
        let Some(call) = state.calls.get_mut(thread) else { return false };
        if !std::mem::replace(&mut call.closing, true) {
            self.after(call, Timer::Close, CLOSE);
        }
        true
    }
    pub fn active(&self, thread: &str) -> bool {
        self.state().calls.contains_key(thread)
    }
    /// Whether the call is made on this computer.
    pub fn here(&self, thread: &str) -> bool {
        self.state().calls.get(thread).is_some_and(Call::here)
    }
    /// What the call's view shows.
    pub fn status(&self, thread: &str) -> Value {
        let state = self.state();
        let Some(call) = state.calls.get(thread) else {
            return json!({ "active": false, "working": false, "closing": false, "lines": [] });
        };
        let lines = call.lines.iter().skip(call.lines.len().saturating_sub(6));
        json!({
            "active": true, "inputReady": call.heard, "working": call.working, "closing": call.closing,
            "awaitingScreenAnswer": call.screens > 0,
            "lines": lines.map(|line| json!({ "role": line.role(), "text": line.text })).collect::<Vec<_>>(),
        })
    }
    pub fn add_text(&self, thread: &str, text: &str, aloud: bool) {
        if let Some(call) = self.state().calls.get(thread) {
            let channel = aloud.then_some("speakable");
            for piece in pieces(text, PIECE) {
                call.send(append(None, piece, channel));
            }
        }
    }
    /// The window that makes the call has played everything there was.
    pub fn played(&self, thread: &str) {
        if let Some(call) = self.state().calls.get_mut(thread) {
            self.plan(call);
        }
    }

    /// Whether what the conversation's agent does matters to a call.
    pub fn follows(&self, thread: &str) -> bool {
        let state = self.state();
        state.calls.get(thread).is_some_and(Call::here) || state.results.tracks(thread)
    }
    /// The agent took up the message with this id.
    pub fn begins(&self, thread: &str, request: &str) {
        let mut state = self.state();
        let Some(origin) = state.results.begin(thread, request) else { return };
        if let Some(call) = state.calls.get_mut(thread) {
            call.request = origin.request.filter(|_| origin.call == call.number);
        }
    }
    /// The agent started or ended a turn.
    pub fn works(&self, thread: &str, working: bool) {
        let mut state = self.state();
        if !working {
            state.results.ended(thread);
        }
        let Some(call) = state.calls.get_mut(thread).filter(|call| call.here() && call.working != working) else { return };
        call.working = working;
        if !working {
            call.request = None;
        }
        let text = if working { "[STATUS] DSH is working on the current turn." } else { "[STATUS] The current DSH turn is no longer running." };
        call.answer(None, text);
    }
    /// The agent finished a message.
    pub fn says(&self, thread: &str, text: &str, message: Option<&str>) {
        let mut state = self.state();
        let State { calls, results, .. } = &mut *state;
        let call = calls.get_mut(thread).filter(|call| call.here());
        if let (Some((work, origin)), Some(message)) = (results.running(thread), message)
            && Openings::default().channel(text) == Some(Channel::Speakable)
        {
            let entry = results.complete(thread, &work, message);
            if let (Some(entry), Some(call)) = (entry.filter(|entry| entry.told == Told::Pending), call) {
                let request = origin.request.filter(|_| origin.call == call.number);
                self.offer(call, results, &entry, request.as_deref(), text);
                self.plan(call);
            }
            return;
        }
        if let Some(call) = call {
            let request = call.request.clone();
            call.answer(request.as_deref(), text);
        }
    }
}

#[cfg(test)]
#[path = "call_tests.rs"]
pub(crate) mod tests;
