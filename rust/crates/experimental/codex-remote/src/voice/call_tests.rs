use super::*;
use crate::{
    host::Outgoing,
    relay::{Refusal, Request, Response},
};
use futures::{StreamExt, sink, stream};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use tokio::sync::watch;

/// The voice service's side of a call.
pub(crate) struct Far {
    url: String,
    headers: HashMap<&'static str, String>,
    sent: mpsc::UnboundedReceiver<Value>,
    give: Option<mpsc::UnboundedSender<Value>>,
}
impl Far {
    pub(crate) async fn hear(&self, value: Value) {
        self.give.as_ref().unwrap().send(value).unwrap();
        settle().await;
    }
    pub(crate) async fn done(&self, role: &str, text: &str) {
        self.hear(json!({ "type": "turn.done", "turn": { "role": role, "transcript": text } })).await;
    }
    async fn delta(&self, side: &str, text: &str) {
        self.hear(json!({ "type": format!("{side}_transcript.added"), "item": { "text": text } })).await;
    }
    pub(crate) async fn delegate(&self, id: &str, text: &str) {
        let item = json!({ "id": id, "type": "delegation", "target": "client", "content": [{ "type": "input_text", "text": text }] });
        self.hear(json!({ "type": "delegation.created", "item": item })).await;
    }
    /// What DSH has sent since the last look.
    pub(crate) fn sent(&mut self) -> Vec<Value> {
        std::iter::from_fn(|| self.sent.try_recv().ok()).collect()
    }
    /// The same as `channel: text`, with the request it is for.
    pub(crate) fn texts(&mut self) -> Vec<String> {
        let sent = self.sent().into_iter().filter(|sent| sent["type"] != "session.close");
        sent.map(|sent| {
            let text = sent["content"][0]["text"].as_str().unwrap();
            let to = sent["delegation_item_id"].as_str().map_or(String::new(), |id| format!("{id} "));
            format!("{to}{}: {text}", sent["channel"].as_str().unwrap_or("-"))
        }).collect()
    }
}
#[derive(Default)]
pub(crate) struct Net1 {
    pub(crate) far: Mutex<VecDeque<Far>>,
    /// The calls it was asked to make, and its answer to each.
    pub(crate) made: Mutex<Vec<Request>>,
    answer: Option<(u16, String, Value)>,
    refuse: Mutex<VecDeque<u16>>,
    hangs: bool,
    tried: Mutex<Vec<String>>,
}
impl Net1 {
    pub(crate) fn answering(answer: Response) -> Self {
        Self { answer: Some((answer.status, answer.location.unwrap_or_default(), answer.body)), ..Self::default() }
    }
}
#[async_trait]
impl Net for Net1 {
    async fn credentials(&self) -> Option<Credentials> {
        Some(Credentials { access: "test-access".into(), account: "acct".into() })
    }
    async fn request(&self, request: Request) -> Result<Response, String> {
        self.made.lock().unwrap().push(request);
        let (status, location, body) = self.answer.clone().expect("a call that can be made");
        Ok(Response { status, location: Some(location), body, ..Response::default() })
    }
    async fn connect(&self, url: Url, headers: Vec<(&'static str, String)>) -> Result<Socket, Refusal> {
        self.tried.lock().unwrap().push(url.to_string());
        if self.hangs {
            std::future::pending::<()>().await;
        }
        if let Some(status) = self.refuse.lock().unwrap().pop_front() {
            return Err(Refusal { status: Some(status), retry_after: None, message: format!("HTTP {status}") });
        }
        let (out, sent) = mpsc::unbounded_channel();
        let (give, frames) = mpsc::unbounded_channel::<Value>();
        self.far.lock().unwrap().push_back(Far { url: url.into(), headers: headers.into_iter().collect(), sent, give: Some(give) });
        let out = sink::unfold(out, |out, frame| async move {
            if let Frame::Text(text) = frame {
                out.send(serde_json::from_str(&text).unwrap()).map_err(|_| "closed".to_owned())?;
            }
            Ok(out)
        });
        let frames = stream::unfold(frames, |mut frames| async move { Some((Ok(Frame::Text(frames.recv().await?.to_string())), frames)) });
        Ok(Socket { out: Box::pin(out), frames: frames.boxed() })
    }
    async fn upload(&self, _: Url, _: Vec<(&'static str, String)>, _: Vec<u8>) -> Result<u16, String> {
        unreachable!("nothing is uploaded")
    }
}
#[derive(Default)]
struct Agent {
    turns: Mutex<Vec<String>>,
    /// What the agent says in each turn.
    says: Mutex<VecDeque<Vec<&'static str>>>,
    queued: Mutex<Vec<(String, String)>>,
    /// Held shut, a request waits to be queued.
    shut: watch::Sender<bool>,
    notes: Mutex<Vec<(String, String)>>,
    forgets: bool,
    farewells: Vec<&'static str>,
    judged: AtomicUsize,
    asks: Mutex<Option<(Voice, Value)>>,
    answer: Mutex<Option<Answer>>,
}
#[async_trait]
impl Work for Agent {
    async fn delegate(&self, thread: &str, text: &str, said: Said) -> Result<(), Fault> {
        self.turns.lock().unwrap().push(text.into());
        let says = self.says.lock().unwrap().pop_front().unwrap_or_default();
        says.into_iter().for_each(|text| said(text));
        let asks = self.asks.lock().unwrap().take();
        if let Some((voice, request)) = asks {
            let answer = voice.ask(thread, &request).await;
            *self.answer.lock().unwrap() = Some(answer);
        }
        if text == "fail" { Err(Fault::internal("no model")) } else { Ok(()) }
    }
    async fn queue(&self, _: &str, text: &str, id: &str) -> Result<(), Fault> {
        self.queued.lock().unwrap().push((id.into(), text.into()));
        self.shut.subscribe().wait_for(|shut| !*shut).await.unwrap();
        Ok(())
    }
    async fn record(&self, _: &str, text: &str, id: &str) -> bool {
        self.notes.lock().unwrap().push((id.into(), text.into()));
        !self.forgets
    }
    async fn recorded(&self, _: &str, ids: &[String]) -> Vec<String> {
        let notes = self.notes.lock().unwrap();
        ids.iter().filter(|id| !self.forgets && notes.iter().any(|(held, _)| held == *id)).cloned().collect()
    }
    async fn result(&self, _: &str, message: &str) -> Option<String> {
        Some(format!("Result stored as {message}"))
    }
    async fn hangs_up(&self, text: &str) -> bool {
        self.judged.fetch_add(1, SeqCst);
        self.farewells.contains(&text)
    }
}

async fn settle() {
    sleep(Duration::from_millis(5)).await;
}
struct Stage {
    voice: Voice,
    net: Arc<Net1>,
    agent: Arc<Agent>,
    phone: Phone,
    told: mpsc::UnboundedReceiver<Outgoing>,
}
impl Stage {
    fn new(net: Net1, agent: Agent, folder: Option<PathBuf>) -> Self {
        let (net, agent) = (Arc::new(net), Arc::new(agent));
        let (out, told) = mpsc::unbounded_channel();
        let setup = Setup { net: net.clone(), user_agent: "test/1".into(), folder };
        Self { voice: Voice::new(setup, agent.clone()), net, agent, phone: Phone::new("p", Some("c".into()), out), told }
    }
    fn plain(agent: Agent) -> Self {
        Self::new(Net1::default(), agent, None)
    }
    async fn call(&self, side: Side, more: Value) -> Result<(), Fault> {
        let mut params = json!({ "threadId": "t1", "transport": { "type": "existingCall", "callId": "rtc_abc" }, "realtimeSessionId": "S1" });
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.voice.start(&params, side, &CancellationToken::new()).await
    }
    async fn from_phone(&self) -> Far {
        self.call(Side::Phone(self.phone.clone()), json!({})).await.unwrap();
        self.far()
    }
    async fn from_here(&self) -> Far {
        self.call(Side::Computer { messages: vec![], waiting: vec![] }, json!({})).await.unwrap();
        self.far()
    }
    fn far(&self) -> Far {
        self.net.far.lock().unwrap().pop_front().expect("the call was joined")
    }
    /// What the phone was told, as `method field`.
    fn told(&mut self, field: &str) -> Vec<String> {
        let told = std::iter::from_fn(|| self.told.try_recv().ok().map(|sent| sent.message));
        told.map(|told| {
            let method = told["method"].as_str().unwrap().trim_start_matches("thread/realtime/").to_owned();
            assert_eq!(told["params"]["threadId"], "t1");
            told["params"][field].as_str().map_or(method.clone(), |value| format!("{method} {value}"))
        }).collect()
    }
    fn turns(&self) -> Vec<String> {
        self.agent.turns.lock().unwrap().clone()
    }
    fn queued(&self) -> Vec<String> {
        self.agent.queued.lock().unwrap().iter().map(|(_, text)| text.clone()).collect()
    }
}
fn seconds(seconds: f32) -> tokio::time::Sleep {
    sleep(Duration::from_secs_f32(seconds))
}

#[tokio::test(start_paused = true)]
async fn a_phone_s_call_is_joined_beside_it() {
    let mut stage = Stage::plain(Agent::default());
    let mut far = stage.from_phone().await;
    assert_eq!(far.url, "wss://api.openai.com/v1/live/rtc_abc");
    assert_eq!((far.headers["authorization"].as_str(), far.headers["chatgpt-account-id"].as_str()), ("Bearer test-access", "acct"));
    assert_eq!((far.headers["x-session-id"].as_str(), far.headers["openai-alpha"].as_str()), ("S1", "quicksilver=v2"));
    assert_eq!(stage.told("version"), ["started v3"]);
    assert!(stage.voice.stop("t1"));
    settle().await;
    assert_eq!(far.sent(), [json!({ "type": "session.close" })]);
    assert!(far.sent.is_closed(), "the socket is closed");
    assert_eq!(stage.told("reason"), ["closed requested"]);
    assert!(!stage.voice.stop("t1"));
    let refused = stage.call(Side::Phone(stage.phone.clone()), json!({ "transport": { "type": "websocket" } })).await;
    assert!(refused.unwrap_err().message().contains("already set up"));
}
#[tokio::test(start_paused = true)]
async fn a_call_that_is_not_there_yet_is_tried_again_and_then_elsewhere() {
    let stage = Stage::plain(Agent::default());
    *stage.net.refuse.lock().unwrap() = [404, 404, 403].into();
    let far = stage.from_phone().await;
    assert_eq!(far.url, "wss://realtime.chatgpt.com/v1/live/rtc_abc");
    assert_eq!(stage.net.tried.lock().unwrap().len(), 4);
    *stage.net.refuse.lock().unwrap() = [403, 500].into();
    let failed = stage.call(Side::Phone(stage.phone.clone()), json!({})).await;
    assert_eq!(failed.unwrap_err().message(), "HTTP 500");
    assert!(!stage.voice.active("t1"));
}
#[tokio::test(start_paused = true)]
async fn a_call_stopped_while_it_is_joined_does_not_come_back() {
    let stage = Arc::new(Stage::new(Net1 { hangs: true, ..Net1::default() }, Agent::default(), None));
    for by_caller in [false, true] {
        let stop = CancellationToken::new();
        let (held, token) = (stage.clone(), stop.clone());
        let params = json!({ "threadId": "t1", "transport": { "type": "existingCall", "callId": "rtc_abc" } });
        let opening = tokio::spawn(async move { held.voice.start(&params, Side::Phone(held.phone.clone()), &token).await });
        settle().await;
        if by_caller { stop.cancel() } else { assert!(stage.voice.stop("t1")) }
        assert!(opening.await.unwrap().is_err());
        assert!(!stage.voice.active("t1") && !stage.voice.stop("t1"));
    }
}
#[tokio::test(start_paused = true)]
async fn a_dropped_call_ends_with_a_reason() {
    let mut stage = Stage::plain(Agent::default());
    let mut far = stage.from_phone().await;
    far.give = None;
    settle().await;
    assert_eq!(stage.told("reason"), ["started", "closed transportClosed"]);
    assert!(!stage.voice.active("t1"));
}
#[tokio::test(start_paused = true)]
async fn a_spoken_request_runs_as_a_turn_and_is_answered_aloud() {
    let agent = Agent { says: Mutex::new([vec!["[STATUS] Looking.", "[ANALYSIS] no", "[COMPLETE] It is done."]].into()), ..Agent::default() };
    let mut stage = Stage::plain(agent);
    let mut far = stage.from_phone().await;
    far.delta("input", "hel").await;
    far.done("assistant", "Sure.").await;
    far.delegate("d1", "  list files ").await;
    assert_eq!(stage.told("role"), ["started", "transcript/delta user", "transcript/done assistant"]);
    assert_eq!(far.texts(), ["d1 commentary: [STATUS] Looking.", "d1 speakable: [COMPLETE] It is done."]);
    far.delegate("d2", "fail").await;
    assert_eq!(far.texts(), ["d2 speakable: [COMPLETE] I could not do that: no model"]);
    assert_eq!(stage.turns(), ["list files", "fail"]);
    assert_eq!(stage.voice.status("t1")["working"], false);
    far.hear(json!({ "type": "error", "error": { "message": "boom" } })).await;
    assert_eq!(stage.told("message"), ["error boom"]);
}
#[tokio::test(start_paused = true)]
async fn the_microphone_counts_as_ready_with_its_first_sound() {
    let stage = Stage::plain(Agent::default());
    let far = stage.from_phone().await;
    for audio in [json!(""), json!(null), json!(0), json!([])] {
        far.hear(json!({ "type": "session.input_audio.append", "audio": audio })).await;
    }
    far.hear(json!({ "type": "session.output_audio.delta", "audio": "sound" })).await;
    assert_eq!(stage.voice.status("t1")["inputReady"], false);
    far.hear(json!({ "type": "session.input_audio.append", "audio": "sound" })).await;
    assert_eq!(stage.voice.status("t1")["inputReady"], true);
    let _next = stage.from_phone().await;
    assert_eq!(stage.voice.status("t1")["inputReady"], false);
    stage.voice.stop("t1");
    assert_eq!(stage.voice.status("t1"), json!({ "active": false, "working": false, "closing": false, "lines": [] }));
}
#[tokio::test(start_paused = true)]
async fn a_spoken_answer_goes_to_the_agent_s_question() {
    let stage = Stage::plain(Agent::default());
    let mut far = stage.from_phone().await;
    let question = json!({ "questions": [{ "id": "pick", "question": "Which city?" }] });
    *stage.agent.asks.lock().unwrap() = Some((stage.voice.clone(), question));
    far.delegate("task", "Ask me to choose").await;
    let asked = far.texts();
    assert!(asked.len() == 1 && asked[0].starts_with("task speakable: [QUESTION]") && asked[0].ends_with("Which city?"), "{asked:?}");
    assert_eq!(stage.voice.status("t1")["working"], true);
    far.done("user", "東京です").await;
    far.delegate("echo", "東京です").await;
    let answer = stage.agent.answer.lock().unwrap().take().unwrap();
    assert_eq!(answer.unwrap(), json!({ "answers": [{ "id": "pick", "selected": [], "custom": "東京です" }] }));
    assert_eq!((stage.turns().len(), &stage.voice.status("t1")["working"]), (1, &json!(false)));
}
#[tokio::test(start_paused = true)]
async fn a_question_nobody_asks_aloud_goes_to_the_screen() {
    let stage = Stage::plain(Agent::default());
    let _far = stage.from_phone().await;
    let since = Instant::now();
    let long = "x".repeat(500);
    for (text, why) in [("Which city?", "No voice response"), (long.as_str(), "Could not send")] {
        let answer = stage.voice.ask("t1", &json!({ "questions": [{ "id": "a", "question": text }] })).await;
        assert!(answer.unwrap_err().message().starts_with(why));
    }
    assert_eq!(since.elapsed().as_secs(), 15);
    assert!(stage.voice.ask("t2", &json!({})).await.unwrap_err().message().contains("No voice call"));
}
#[tokio::test(start_paused = true)]
async fn a_result_is_background_while_people_talk() {
    let stage = Stage::plain(Agent::default());
    let mut far = stage.from_here().await;
    far.delta("input", "少し待って").await;
    far.hear(json!({ "type": "session.output_audio.delta", "delta": "sound" })).await;
    let lead = "最初に認証の問題が見つかりました。";
    stage.voice.says("t1", &format!("{lead}{}", "次に設定とネットワークを確認しました。".repeat(80)), Some("m"));
    settle().await;
    let sent = far.texts();
    let context = sent.iter().map(|text| text.strip_prefix("commentary: ").unwrap()).collect::<String>();
    assert!(context.starts_with("[BACKGROUND_RESULT]") && context.contains(lead) && context.contains("See the written answer"));
    assert!(context.len() < 2200);
    far.done("user", "少し待って").await;
    far.delta("output", "もちろん。").await;
    far.done("assistant", "もちろん。").await;
    seconds(30.).await;
    assert!(far.sent().is_empty(), "nothing more is said about it");
}
#[tokio::test(start_paused = true)]
async fn a_result_after_the_call_is_told_once_in_the_next() {
    let folder = tempfile::tempdir().unwrap();
    let stage = || Stage::new(Net1::default(), Agent::default(), Some(folder.path().into()));
    let first = stage();
    let far = first.from_here().await;
    far.delegate("d1", "check the weather").await;
    let id = first.agent.queued.lock().unwrap()[0].0.clone();
    first.voice.begins("t1", &id);
    first.voice.stop("t1");
    assert!(first.voice.follows("t1"));
    first.voice.says("t1", "[STATUS] still looking", Some("m0"));
    first.voice.says("t1", "Result of the weather", Some("m1"));
    first.voice.works("t1", false);
    assert!(!first.voice.follows("t1"));
    let store = Store::new(folder.path().join("voice-results"), valid);
    let saved = store.load("t1").await.unwrap();
    assert_eq!((&saved["entries"][0]["state"], &saved["entries"][0]["messageId"]), (&json!("pending"), &json!("m1")));
    assert!(!saved.to_string().contains("weather"), "only that there is one");

    let second = stage();
    let mut far = second.from_here().await;
    let screen = second.voice.asks_on_screen("t1").unwrap();
    seconds(20.).await;
    assert!(far.texts().iter().all(|text| text.contains("[SCREEN_CHOICE]")));
    second.voice.answered_on_screen("t1", screen, Some(&json!({ "answers": [{ "selected": ["Tokyo"] }] })));
    seconds(1.5).await;
    let sent = far.texts();
    assert_eq!(sent[0], "commentary: [STATUS] The user chose on screen: [\"Tokyo\"]. The task can continue.");
    assert!(sent[1].contains("[BACKGROUND_RESULT]") && sent[1].ends_with("Result stored as m1"), "{sent:?}");
    assert!(sent[2].starts_with("speakable: [BACKGROUND_RESULT_READY]") && sent.len() == 3);
    far.hear(json!({ "type": "session.output_audio.delta", "delta": "sound" })).await;
    far.done("assistant", "The result is ready.").await;
    seconds(5.).await;
    assert_eq!(store.load("t1").await.unwrap()["entries"][0]["state"], "heard");
    seconds(30.).await;
    assert!(far.sent().is_empty(), "it is told once");
}
#[tokio::test(start_paused = true)]
async fn a_result_the_voice_does_not_mention_is_left_to_the_chat() {
    let stage = Stage::plain(Agent::default());
    let mut far = stage.from_here().await;
    far.delegate("d1", "check").await;
    let id = stage.agent.queued.lock().unwrap()[0].0.clone();
    stage.voice.begins("t1", &id);
    stage.voice.says("t1", "Done.", Some("m1"));
    seconds(60.).await;
    let sent = far.texts();
    assert_eq!(sent[0], "d1 commentary: [STATUS] DSH accepted this request into its task queue.");
    assert!(sent[1].starts_with("d1 commentary: [BACKGROUND_RESULT]"));
    assert_eq!(sent.iter().filter(|text| text.contains("RESULT_READY")).count(), 2);
}
#[tokio::test(start_paused = true)]
async fn a_phone_s_call_is_handed_to_the_agent_when_it_ends() {
    let stage = Stage::plain(Agent::default());
    let far = stage.from_phone().await;
    far.done("user", "Check the repo").await;
    far.delegate("d1", "list files").await;
    far.done("assistant", "Hi!").await;
    stage.voice.stop("t1");
    settle().await;
    let turns = stage.turns();
    assert_eq!((turns.len(), turns[0].as_str()), (2, "list files"));
    assert!(turns[1].starts_with("You: Check the repo\nVoice: Hi!\n\nThe voice call has ended."));
    let side = Side::Phone(stage.phone.clone());
    stage.call(side, json!({ "flushTranscriptTailOnSessionEnd": false })).await.unwrap();
    stage.far().done("user", "Hello").await;
    stage.voice.stop("t1");
    settle().await;
    assert_eq!(stage.turns().len(), 2);
}
#[tokio::test(start_paused = true)]
async fn a_call_on_this_computer_leaves_a_note_that_outlives_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::new(folder.path().join("voice-transcript-recovery"), kept);
    let first = Stage::new(Net1::default(), Agent { forgets: true, ..Agent::default() }, Some(folder.path().into()));
    let far = first.from_here().await;
    far.delta("input", "unconfirmed").await;
    far.done("assistant", "Confirmed before the restart.").await;
    let saved = store.load("t1").await.unwrap();
    assert_eq!(saved["entries"], json!([{ "callId": saved["id"], "role": "assistant", "text": "Confirmed before the restart." }]));
    assert_eq!(store.load("other").await, None);
    first.voice.stop_all();
    settle().await;
    assert_eq!(store.load("t1").await.unwrap(), saved, "the conversation does not have it");

    let second = Stage::new(Net1::default(), Agent::default(), Some(folder.path().into()));
    let mut far = second.from_here().await;
    settle().await;
    let context = far.texts().concat();
    assert!(context.contains("Confirmed before the restart") && !context.contains("unconfirmed"));
    far.done("user", "And now this").await;
    far.give = None;
    settle().await;
    let notes = second.agent.notes.lock().unwrap().clone();
    assert_eq!((notes.len(), notes[0].0.as_str()), (2, saved["id"].as_str().unwrap()));
    assert!(notes[0].1.ends_with("Voice: Confirmed before the restart.") && notes[1].1.ends_with("You: And now this"));
    assert_eq!(store.load("t1").await, None);
    assert!(second.turns().is_empty() && second.queued().is_empty(), "a note is no turn");
}
#[tokio::test(start_paused = true)]
async fn a_goodbye_on_the_phone_is_left_to_the_agent() {
    let stage = Stage::plain(Agent::default());
    let side = || Side::Phone(stage.phone.clone());
    stage.call(side(), json!({ "hangUpOnGoodbye": true })).await.unwrap();
    let far = stage.far();
    far.done("user", "check the build").await;
    far.done("user", "ok, bye").await;
    seconds(5.).await;
    assert_eq!(stage.turns(), ["ok, bye"]);
    assert!(stage.voice.active("t1"));
    far.delegate("d1", "bye").await;
    far.done("user", "bye").await;
    seconds(5.).await;
    assert_eq!(stage.turns(), ["ok, bye", "bye"], "the voice handed it over itself");
}
#[tokio::test(start_paused = true)]
async fn a_hang_up_ends_the_call_while_earlier_work_is_still_queued() {
    let stage = Stage::plain(Agent { farewells: vec!["えー、じゃあ今日はこの辺でね"], ..Agent::default() });
    stage.agent.shut.send_replace(true);
    let mut far = stage.from_here().await;
    stage.voice.works("t1", true);
    far.delegate("d1", "「バイバイ」の意味を調べて").await;
    assert!(stage.voice.asks_on_screen("t1").is_some());
    far.delta("input", "えー").await;
    far.delegate("d2", "えーじゃあ今日はこの辺でね").await;
    assert!(stage.voice.active("t1"), "words that are not final do not end it");
    far.done("user", "えー、じゃあ今日はこの辺でね").await;
    assert!(!stage.voice.active("t1"));
    settle().await;
    assert_eq!(far.sent().last(), Some(&json!({ "type": "session.close" })));
    stage.agent.shut.send_replace(false);
    seconds(10.).await;
    assert_eq!((stage.queued().len(), stage.agent.judged.load(SeqCst)), (1, 1));
}
#[tokio::test(start_paused = true)]
async fn a_sign_off_ends_the_call_without_a_request() {
    let farewell = "作業はそのままで。私はそろそろ失礼するね。";
    let stage = Stage::plain(Agent { farewells: vec![farewell], ..Agent::default() });
    let far = stage.from_here().await;
    far.done("user", "電話は切らないでね。").await;
    assert!(stage.voice.active("t1"));
    far.done("user", farewell).await;
    assert!(!stage.voice.active("t1") && stage.queued().is_empty());
}
#[tokio::test(start_paused = true)]
async fn a_call_that_is_to_end_waits_for_the_voice() {
    let stage = Stage::plain(Agent::default());
    let _far = stage.from_phone().await;
    assert!(stage.voice.finish("t1"));
    let status = stage.voice.status("t1");
    assert!(status["closing"] == true && status["active"] == true);
    seconds(21.).await;
    assert!(!stage.voice.active("t1") && !stage.voice.finish("t1"));
}
#[tokio::test(start_paused = true)]
async fn what_the_voice_promises_is_handed_over() {
    let stage = Stage::plain(Agent { says: Mutex::new([vec!["[FINAL] Which city do you want?"]].into()), ..Agent::default() });
    let far = stage.from_phone().await;
    far.done("user", "do you like music").await;
    far.done("assistant", "I do, quite a lot.").await;
    seconds(4.).await;
    assert!(stage.turns().is_empty(), "it answered that itself");
    far.delegate("d1", "weather tomorrow").await;
    far.done("user", "Shenzhen").await;
    far.done("assistant", "Shenzhen, a fine city.").await;
    seconds(4.).await;
    far.done("user", "and the news").await;
    far.done("assistant", "Sure, let me check that.").await;
    seconds(4.).await;
    assert_eq!(stage.turns(), ["weather tomorrow", "Shenzhen", "and the news"]);
}
