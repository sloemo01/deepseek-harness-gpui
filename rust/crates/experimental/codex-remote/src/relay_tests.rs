use super::*;
use crate::host::Methods;
use std::collections::VecDeque as Queue;

struct Nothing;
#[async_trait]
impl Methods for Nothing {
    async fn call(&self, method: &str, params: &Value, phone: &Phone, stop: &CancellationToken) -> Option<Result<Value, Fault>> {
        match method {
            "initialize" => Some(Ok(json!({}))),
            "big" => Some(Ok(json!({ "big": "x".repeat(params["size"].as_u64()? as usize) }))),
            "ask" => Some(phone.ask("question", json!({}), stop).await),
            _ => None,
        }
    }
}

type Answer = Box<dyn Fn(&str, &Value) -> Response + Send + Sync>;
/// The relay's side of one line.
struct Far {
    headers: HashMap<&'static str, String>,
    sent: mpsc::UnboundedReceiver<Frame>,
    give: mpsc::UnboundedSender<Result<Frame, String>>,
}
impl Far {
    fn send(&self, value: Value) {
        self.give.send(Ok(Frame::Text(value.to_string()))).unwrap();
    }
    fn message(&self, sequence: i64, message: Value) {
        self.send(json!({"type": "client_message", "client_id": "phone", "stream_id": "st", "seq_id": sequence, "message": message}));
    }
    async fn next(&mut self) -> Value {
        loop {
            match self.sent.recv().await.expect("the line is open") {
                Frame::Text(text) => return serde_json::from_str(&text).unwrap(),
                _ => continue,
            }
        }
    }
}
#[derive(Default)]
struct FakeState {
    requests: Vec<(String, Value, HashMap<&'static str, String>)>,
    refusals: Queue<Refusal>,
    lines: Queue<Far>,
    opened: Vec<Instant>,
    signed_out: bool,
}
struct Fake {
    state: Mutex<FakeState>,
    answer: Answer,
    came: tokio::sync::Notify,
}
impl Fake {
    fn new(answer: impl Fn(&str, &Value) -> Response + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self { state: Mutex::default(), answer: Box::new(answer), came: tokio::sync::Notify::new() })
    }
    async fn line(&self) -> Far {
        loop {
            if let Some(line) = self.state.lock().unwrap().lines.pop_front() {
                return line;
            }
            self.came.notified().await;
        }
    }
    fn paths(&self) -> Vec<String> {
        self.state.lock().unwrap().requests.iter().map(|(path, _, _)| path.rsplit("control/").next().unwrap().to_owned()).collect()
    }
}
#[async_trait]
impl Net for Fake {
    async fn credentials(&self) -> Option<Credentials> {
        (!self.state.lock().unwrap().signed_out).then(|| Credentials { access: "tok".into(), account: "acct".into() })
    }
    async fn request(&self, request: Request) -> Result<Response, String> {
        let (url, body) = (request.url.to_string(), request.body.unwrap_or(Value::Null));
        let path = format!("{} {url}", request.method);
        let answer = (self.answer)(&path, &body);
        self.state.lock().unwrap().requests.push((path, body, request.headers.into_iter().collect()));
        Ok(answer)
    }
    async fn connect(&self, url: Url, headers: Vec<(&'static str, String)>) -> Result<Socket, Refusal> {
        assert_eq!(url.as_str(), "wss://chatgpt.com/backend-api/wham/remote/control/server");
        let mut state = self.state.lock().unwrap();
        state.opened.push(Instant::now());
        if let Some(refusal) = state.refusals.pop_front() {
            return Err(refusal);
        }
        let (out, sent) = mpsc::unbounded_channel();
        let (give, frames) = mpsc::unbounded_channel();
        state.lines.push_back(Far { headers: headers.into_iter().collect(), sent, give });
        self.came.notify_one();
        let out = futures::sink::unfold(out, |out, frame| async move {
            out.send(frame).map_err(|_| "closed".to_owned())?;
            Ok(out)
        });
        let frames = futures::stream::unfold(frames, |mut frames| async move { Some((frames.recv().await?, frames)) });
        Ok(Socket { out: Box::pin(out), frames: Box::pin(frames) })
    }
    async fn upload(&self, _: Url, _: Vec<(&'static str, String)>, _: Vec<u8>) -> Result<u16, String> {
        Err("no uploads here".into())
    }
}

fn ok(body: Value) -> Response {
    Response { status: 200, body, ..Response::default() }
}
fn refused(status: u16, retry_after: Option<&str>) -> Refusal {
    Refusal { status: Some(status), retry_after: retry_after.map(str::to_owned), message: String::new() }
}
fn signed_up() -> Value {
    let expires = (Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
    json!({"environment_id": "env", "server_id": "srv", "remote_control_token": "rct", "expires_at": expires})
}
fn service(path: &str, _: &Value) -> Response {
    if path.ends_with("/pair") {
        let mut value = signed_up();
        value["pairing_code"] = json!("123");
        value["manual_pairing_code"] = json!("ABCD-EFGH");
        return ok(value);
    }
    ok(if path.ends_with("/pair/status") { json!({"claimed": true}) } else { signed_up() })
}
struct Setup {
    net: Arc<Fake>,
    relay: Arc<Relay>,
    folder: tempfile::TempDir,
}
fn relay(net: &Arc<Fake>, folder: &tempfile::TempDir) -> Arc<Relay> {
    Relay::new(Options {
        net: net.clone(),
        host: Host::new(Arc::new(Nothing)),
        file: folder.path().join("state/remote.json"),
        name: "DSH (test)".into(),
        user_agent: "dsh/1".into(),
        version: "1".into(),
        base: BASE.into(),
    })
    .unwrap_or_else(|error| panic!("{}", error.message))
}
fn setup(answer: impl Fn(&str, &Value) -> Response + Send + Sync + 'static) -> Setup {
    let (net, folder) = (Fake::new(answer), tempfile::tempdir().unwrap());
    Setup { relay: relay(&net, &folder), net, folder }
}
async fn pause(time: Duration) {
    tokio::time::sleep(time).await;
}
const MOMENT: Duration = Duration::from_millis(20);

#[tokio::test(start_paused = true)]
async fn nothing_is_contacted_or_written_until_it_is_switched_on() {
    let setup = setup(service);
    assert_eq!(setup.relay.status()["status"], "stopped");
    setup.relay.disable().await;
    pause(Duration::from_secs(3600)).await;
    let state = setup.net.state.lock().unwrap();
    assert!(state.requests.is_empty() && state.opened.is_empty());
    assert_eq!(std::fs::read_dir(setup.folder.path()).unwrap().count(), 0);
}

#[test]
fn only_chatgpt_or_this_machine_is_spoken_to() {
    for good in [BASE, "https://eu.chatgpt.com/x", "http://127.0.0.1:1234/backend-api/", "http://[::1]:1/"] {
        assert!(Endpoints::new(good).is_ok(), "{good}");
    }
    for bad in ["https://example.com/", "http://chatgpt.com/", "https://chatgpt.com.evil.org/", "https://evilchatgpt.com/", "https://127.0.0.1/", "x"] {
        assert_eq!(Endpoints::new(bad).err().unwrap().code, "unsupported-host", "{bad}");
    }
    let local = Endpoints::new("http://127.0.0.1:1234/backend-api").unwrap();
    assert_eq!(local.socket().as_str(), "ws://127.0.0.1:1234/backend-api/wham/remote/control/server");
    assert!(local.clients("a/b", Some("c?d")).as_str().ends_with("/environments/a%2Fb/clients/c%3Fd"));
}

#[tokio::test(start_paused = true)]
async fn it_signs_up_pairs_and_carries_messages_in_pieces() {
    let Setup { net, relay, .. } = setup(service);
    let pairing = relay.pair().await.unwrap();
    assert_eq!((&pairing["pairingCode"], &pairing["manualCode"]), (&json!("123"), &json!("ABCD-EFGH")));
    assert_eq!(relay.pairing_status("123").await.unwrap(), json!({"claimed": true}));
    assert!(relay.pairing_status("").await.is_err());
    assert_eq!(net.paths(), ["server/enroll", "server/pair", "server/pair/status"]);
    {
        let state = net.state.lock().unwrap();
        assert_eq!((&state.requests[0].2["authorization"], &state.requests[1].2["authorization"]), (&"Bearer tok".into(), &"Bearer rct".into()));
        assert_eq!(state.requests[2].1, json!({"pairing_code": "123"}));
        assert!(state.opened.is_empty(), "a pairing alone opens no line");
    }
    relay.enable().await;
    let mut far = net.line().await;
    assert_eq!((far.headers["x-codex-server-id"].as_str(), far.headers["x-codex-name"].as_str()), ("srv", STANDARD.encode("DSH (test)").as_str()));
    assert!(!far.headers.contains_key("x-codex-subscribe-cursor"));
    far.message(1, json!({"id": 1, "method": "initialize"}));
    assert_eq!(far.next().await["message"], json!({"id": 1, "result": {}}));
    far.message(2, json!({"id": 2, "method": "big", "params": {"size": 400_000}}));
    far.message(3, json!({"id": 3, "method": "missing"}));
    let (mut bytes, mut count) = (vec![], 0);
    let last = loop {
        let frame = far.next().await;
        if frame["type"] != "server_message_chunk" {
            break frame;
        }
        assert_eq!((&frame["segment_id"], &frame["seq_id"]), (&json!(count), &json!(2)));
        count += 1;
        bytes.extend(STANDARD.decode(frame["message_chunk_base64"].as_str().unwrap()).unwrap());
    };
    assert_eq!((count, &last["seq_id"], &last["message"]["id"]), (4, &json!(3), &json!(3)), "a later message never overtakes the pieces");
    let whole: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(whole["result"]["big"].as_str().unwrap().len(), 400_000);
    let status = relay.status();
    assert_eq!((&status["status"], &status["phones"], &status["enrolled"]), (&json!("connected"), &json!(1), &json!(true)));
    relay.disable().await;
    assert_eq!((&relay.status()["status"], &relay.status()["phones"]), (&json!("stopped"), &json!(0)));
}

#[tokio::test(start_paused = true)]
async fn a_dropped_line_continues_where_the_phone_was() {
    let Setup { net, relay, .. } = setup(service);
    relay.enable().await;
    let mut far = net.line().await;
    far.message(1, json!({"id": 1, "method": "initialize"}));
    far.message(2, json!({"id": 2, "method": "missing"}));
    assert_eq!((far.next().await["seq_id"].clone(), far.next().await["seq_id"].clone()), (json!(1), json!(2)));
    far.send(json!({"type": "ack", "client_id": "phone", "stream_id": "st", "seq_id": 1, "cursor": "place"}));
    pause(MOMENT).await;
    drop(far);
    let mut far = net.line().await;
    assert_eq!(far.headers["x-codex-subscribe-cursor"], "place");
    assert_eq!(far.next().await["message"]["id"], 2, "what was not acknowledged is sent again");
    far.message(2, json!({"id": 2, "method": "missing"}));
    far.message(3, json!({"id": 3, "method": "missing"}));
    assert_eq!(far.next().await["message"]["id"], 3, "a repeated message is handled once");
    far.send(json!({"type": "ping", "client_id": "phone", "stream_id": "st", "seq_id": 9}));
    assert_eq!(far.next().await["status"], "active");
    far.send(json!({"type": "ping", "client_id": "phone", "stream_id": "other"}));
    assert_eq!(far.next().await["status"], "unknown");
    far.send(json!({"type": "client_message", "client_id": "phone", "stream_id": "other", "seq_id": 1, "message": {"id": 1, "method": "missing"}}));
    pause(MOMENT).await;
    assert_eq!(relay.status()["clients"], 1);
    far.send(json!({"type": "client_closed", "client_id": "phone", "stream_id": "st"}));
    pause(MOMENT).await;
    assert_eq!(relay.status()["clients"], 0);
}

#[tokio::test(start_paused = true)]
async fn pieces_from_the_phone_are_put_together() {
    let Setup { net, relay, .. } = setup(service);
    relay.enable().await;
    let mut far = net.line().await;
    let message = json!({"id": 1, "method": "initialize"}).to_string();
    let piece = |at: usize, count: usize, part: &str, size: usize| {
        json!({"type": "client_message_chunk", "client_id": "phone", "stream_id": "st", "seq_id": 1, "segment_id": at,
            "segment_count": count, "message_size_bytes": size, "message_chunk_base64": STANDARD.encode(part)})
    };
    let (head, tail) = message.split_at(9);
    far.send(piece(1, 2, tail, message.len()));
    far.send(piece(2, 2, tail, message.len()));
    far.send(piece(1, 2, tail, message.len()));
    far.send(piece(0, 2, head, message.len()));
    assert_eq!(far.next().await["message"]["id"], 1);
    far.send(piece(0, 1, &message, message.len() + 1));
    far.send(json!("not an envelope"));
    far.give.send(Ok(Frame::Text("{bad".into()))).unwrap();
    pause(MOMENT).await;
    assert_eq!((&relay.status()["status"], &relay.status()["lastError"]), (&json!("connected"), &json!("protocol")));
}

#[tokio::test(start_paused = true)]
async fn a_question_needs_a_phone_that_is_there() {
    let Setup { net, relay, .. } = setup(service);
    relay.enable().await;
    let mut far = net.line().await;
    far.message(1, json!({"id": 1, "method": "initialize"}));
    far.next().await;
    far.message(2, json!({"id": 2, "method": "ask"}));
    let question = far.next().await["message"].clone();
    far.message(3, json!({"id": question["id"], "result": {"yes": true}}));
    assert_eq!(far.next().await["message"]["result"], json!({"yes": true}));
    let key = ("phone".to_owned(), "st".to_owned());
    net.state.lock().unwrap().refusals.extend((0..3).map(|_| refused(500, None)));
    drop(far);
    pause(MOMENT).await;
    assert!(relay.send(&key, &json!({"id": "s1", "method": "question"})).await.is_err());
    relay.send(&key, &json!({"method": "note"})).await.unwrap();
    let mut far = net.line().await;
    let mut seen = vec![];
    for _ in 0..3 {
        seen.push(far.next().await["message"].clone());
    }
    assert_eq!(seen[2], json!({"method": "note"}));
    assert!(seen.iter().all(|message| message.get("method").is_none() || message.get("id").is_none()), "a question is never repeated");
}

#[tokio::test(start_paused = true)]
async fn a_silent_line_is_dropped_and_an_answering_one_stays() {
    let Setup { net, relay, .. } = setup(service);
    relay.enable().await;
    let mut far = net.line().await;
    for _ in 0..20 {
        while far.sent.recv().await != Some(Frame::Ping) {}
        far.give.send(Ok(Frame::Pong)).unwrap();
    }
    assert_eq!(relay.status()["reconnects"], 0);
    let quiet = Instant::now();
    let _second = net.line().await;
    assert!((SILENCE..SILENCE + PING).contains(&quiet.elapsed()), "{:?}", quiet.elapsed());
    assert_eq!(relay.status()["reconnects"], 1);
}

#[tokio::test(start_paused = true)]
async fn retries_spread_out_and_honour_what_the_server_asks() {
    let Setup { net, relay, .. } = setup(service);
    net.state.lock().unwrap().refusals.extend([refused(500, None), refused(500, None), refused(429, Some("120")), refused(400, Some("500"))]);
    relay.enable().await;
    let _far = net.line().await;
    let opened = net.state.lock().unwrap().opened.clone();
    let waits: Vec<f64> = opened.windows(2).map(|pair| (pair[1] - pair[0]).as_secs_f64()).collect();
    for (wait, range) in waits.iter().zip([0.5..1.1, 1.0..2.1, 120.0..150.1, 4.0..8.1]) {
        assert!(range.contains(wait), "{waits:?}");
    }
    let now = Utc::now();
    assert_eq!(retry_in("7", now), Some(Duration::from_secs(7)));
    assert_eq!(retry_in("-7", now), Some(Duration::ZERO));
    assert!(retry_in(&(now + chrono::Duration::seconds(60)).to_rfc2822(), now).unwrap() > Duration::from_secs(58));
    assert_eq!(retry_in("soon", now), None);
}

#[tokio::test(start_paused = true)]
async fn an_id_the_relay_keeps_refusing_is_signed_up_again_and_then_replaced() {
    let Setup { net, relay, folder } = setup(service);
    net.state.lock().unwrap().refusals.extend((0..60).map(|_| refused(409, None)));
    relay.enable().await;
    pause(Duration::from_secs(5)).await;
    let file = folder.path().join("state/remote.json");
    let read = || serde_json::from_slice::<Value>(&std::fs::read(&file).unwrap()).unwrap();
    let first = read()["installationId"].clone();
    assert_eq!((&relay.status()["status"], &relay.status()["lastError"]), (&json!("waiting"), &json!("conflict")));
    pause(Duration::from_secs(60)).await;
    assert!(net.paths().iter().any(|path| path == "server/refresh"));
    assert_eq!(read()["installationId"], first);
    pause(Duration::from_secs(20 * 60)).await;
    assert_ne!(read()["installationId"], first);
    assert!(net.paths().iter().filter(|path| *path == "server/enroll").count() >= 2);
}

#[tokio::test(start_paused = true)]
async fn one_sign_up_is_shared_and_refreshed_after_a_restart() {
    let Setup { net, relay: first, folder } = setup(service);
    let (one, two) = tokio::join!(first.pair(), first.pair());
    assert!(one.is_ok() && two.is_ok());
    assert_eq!(net.paths().iter().filter(|path| *path == "server/enroll").count(), 1);
    let second = relay(&net, &folder);
    second.pair().await.unwrap();
    assert_eq!(net.paths()[3..], ["server/refresh", "server/pair"]);
    assert_eq!(net.state.lock().unwrap().requests[3].1["server_id"], "srv");
    let text = std::fs::read_to_string(folder.path().join("state/remote.json")).unwrap();
    assert!(!text.contains("rct") && !text.contains("tok") && !text.contains("acct"), "no secret is saved");
    // A relay that forgot this Mac gets a new sign-up.
    let forgotten = Fake::new(|path, body| if path.ends_with("refresh") { Response { status: 404, ..ok(Value::Null) } } else { service(path, body) });
    relay(&forgotten, &folder).pair().await.unwrap();
    assert_eq!(forgotten.paths(), ["server/refresh", "server/enroll", "server/pair"]);
}

#[tokio::test(start_paused = true)]
async fn without_a_sign_in_it_stops_and_asks_nothing() {
    let Setup { net, relay, .. } = setup(service);
    net.state.lock().unwrap().signed_out = true;
    relay.enable().await;
    pause(Duration::from_secs(600)).await;
    assert_eq!((&relay.status()["status"], &relay.status()["lastError"]), (&json!("stopped"), &json!("not-signed-in")));
    assert!(net.state.lock().unwrap().requests.is_empty());
    net.state.lock().unwrap().signed_out = false;
    relay.enable().await;
    net.line().await;
    assert_eq!(relay.status()["status"], "connected");
}

#[tokio::test(start_paused = true)]
async fn paired_phones_are_listed_and_one_can_be_removed() {
    let Setup { net, relay, .. } = setup(|path, body| {
        if !path.contains("/clients") {
            return service(path, body);
        }
        ok(json!({"items": [{"client_id": "phone", "display_name": "", "device_model": "iPhone", "platform": "ios", "last_seen_at": "2026-01-01T00:00:00Z"}, {"x": 1}]}))
    });
    relay.enable().await;
    let mut far = net.line().await;
    far.message(1, json!({"id": 1, "method": "initialize"}));
    far.next().await;
    let clients = relay.clients().await.unwrap();
    assert_eq!(clients.as_array().unwrap().len(), 1);
    assert_eq!((&clients[0]["name"], &clients[0]["lastSeenAt"]), (&json!("iPhone"), &json!(1_767_225_600_000_i64)));
    relay.revoke("phone").await.unwrap();
    assert_eq!(relay.status()["clients"], 0);
    let paths = net.paths();
    assert!(paths.contains(&"environments/env/clients/phone".to_owned()), "{paths:?}");
    assert!(relay.revoke("").await.is_err());
}
