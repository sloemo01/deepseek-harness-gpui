//! One connection per chat for the WebSocket setting, so a request sends only
//! what is new since the last answer (pi-ai openai-codex-responses.js:649-1240).
//! A connection that fails sends the account's requests over SSE for a while;
//! one request at a time then tries again (subscription-connection.js).
use crate::{accounts::Access, request::session_key};
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message,
        handshake::{client::generate_key, derive_accept_key},
        protocol::Role,
    },
};

const CONNECT: Duration = Duration::from_secs(10);
const IDLE: Duration = Duration::from_secs(5 * 60);
const MAX_AGE: Duration = Duration::from_secs(55 * 60);
const PAUSE: Duration = Duration::from_secs(30);
const MAX_PAUSE: Duration = Duration::from_secs(300);
const SESSIONS: usize = 256;

/// Upgrades need HTTP/1.1. The rest of the route, proxies and certificates
/// included, is the one every other request takes.
pub(crate) static CLIENT: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .http1_only()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT)
        .build()
        .ok()
});

/// The last exchange on a connection, which the service remembers.
struct Exchange {
    request: Value,
    response: String,
    items: Vec<Value>,
}
fn same_request(a: &Value, b: &Value) -> bool {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else {
        return false;
    };
    // A changed output limit still applies to a continued response.
    let rest = |key: &str| !matches!(key, "input" | "previous_response_id" | "max_output_tokens");
    a.keys().chain(b.keys()).filter(|key| rest(key)).all(|key| a.get(key) == b.get(key))
}
impl Exchange {
    /// What `body` adds to this exchange, if it continues it.
    fn added<'a>(&self, body: &'a Value) -> Option<&'a [Value]> {
        if !same_request(&self.request, body) {
            return None;
        }
        let (sent, input) = (self.request["input"].as_array()?, body["input"].as_array()?);
        input.strip_prefix(sent.as_slice())?.strip_prefix(self.items.as_slice())
    }
}

pub(crate) struct Live {
    socket: WebSocketStream<reqwest::Upgraded>,
    created: Instant,
    /// The largest message the service said it takes.
    limit: Option<usize>,
    last: Option<Exchange>,
    /// It already served a request, so the service may have closed it since.
    pub reused: bool,
}
impl Live {
    async fn connect(url: &str, access: &Access, session: &str) -> Option<Self> {
        let key = generate_key();
        let id = session_key(session);
        let request = CLIENT
            .as_ref()?
            .get(url)
            .bearer_auth(&access.token)
            .header("chatgpt-account-id", &access.account_id)
            .header("originator", "pi")
            .header("user-agent", crate::transport::USER_AGENT.as_str())
            .header("OpenAI-Beta", "responses_websockets=2026-02-06")
            .header("x-client-request-id", id)
            .header("session-id", id)
            .header("connection", "Upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-version", "13")
            .header("sec-websocket-key", &key);
        let response = request.send().await.ok()?;
        let header = |name: &str| response.headers().get(name)?.to_str().ok().map(str::to_owned);
        if response.status() != reqwest::StatusCode::SWITCHING_PROTOCOLS
            || header("sec-websocket-accept")? != derive_accept_key(key.as_bytes())
        {
            return None;
        }
        let limit = header("x-codex-websocket-max-message-bytes")
            .and_then(|bytes| bytes.parse().ok())
            .filter(|bytes| *bytes > 0);
        let upgraded = response.upgrade().await.ok()?;
        Some(Self {
            socket: WebSocketStream::from_raw_socket(upgraded, Role::Client, None).await,
            created: Instant::now(),
            limit,
            last: None,
            reused: false,
        })
    }
    /// The message that asks for `body`, or `None` when it is larger than the
    /// service takes here.
    pub fn message(&self, body: &Value) -> Option<String> {
        let mut message = body.clone();
        message["type"] = json!("response.create");
        if let Some(last) = &self.last
            && let Some(added) = last.added(body)
        {
            message["input"] = json!(added);
            message["previous_response_id"] = json!(last.response);
        }
        let message = message.to_string();
        self.limit.is_none_or(|limit| message.len() <= limit).then_some(message)
    }
    pub async fn send(&mut self, message: String) -> bool {
        self.last = None;
        self.socket.send(Message::text(message)).await.is_ok()
    }
    /// The next event, or `None` once the connection is over.
    pub async fn next(&mut self) -> Option<String> {
        loop {
            match self.socket.next().await?.ok()? {
                Message::Text(text) => return Some(text.to_string()),
                Message::Binary(bytes) => return String::from_utf8(bytes.to_vec()).ok(),
                Message::Close(_) => return None,
                _ => {}
            }
        }
    }
}

/// What connections did since the app started, by the report's names.
#[derive(Default, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Counts {
    requests: u64,
    connections_created: u64,
    connections_reused: u64,
    delta_requests: u64,
    websocket_failures: u64,
    sse_fallbacks: u64,
    recovery_attempts: u64,
    recovery_successes: u64,
    recovery_deferrals: u64,
    cooldown_requests: u64,
}
#[derive(Default)]
struct Circuit {
    failures: u32,
    retry: Option<Instant>,
    probing: bool,
}
impl Circuit {
    fn pause(&mut self) {
        let pause = PAUSE * 2u32.pow(self.failures.saturating_sub(1).min(10));
        // 20% either way, so chats do not come back at the same moment.
        let spread = 0.8 + 0.4 * f64::from(chrono::Utc::now().timestamp_subsec_micros()) / 1e6;
        self.retry = Some(Instant::now() + pause.mul_f64(spread).min(MAX_PAUSE));
    }
}
type Key = (String, String);
#[derive(Default)]
struct State {
    /// Connections no request is using, by account and chat.
    idle: HashMap<Key, (Live, u64)>,
    circuits: HashMap<String, Circuit>,
    parked: u64,
    /// Connections of before a sign-in change are not kept.
    epoch: u64,
    counts: Counts,
}
pub(crate) struct Sockets {
    url: String,
    state: Mutex<State>,
}
impl Default for Sockets {
    fn default() -> Self {
        Self::at("https://chatgpt.com/backend-api/codex/responses")
    }
}
impl Sockets {
    fn at(url: &str) -> Self {
        Self { url: url.into(), state: Mutex::default() }
    }
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    /// Close what no request is using and forget past failures.
    pub fn clear(&self) {
        let mut state = self.state();
        state.idle.clear();
        state.circuits.clear();
        state.epoch += 1;
    }
    pub fn counts(&self) -> Counts {
        self.state().counts
    }
    /// Whether this request may use a connection. `None` means SSE.
    pub fn lease(self: &Arc<Self>, session: &str, account: &str) -> Option<Lease> {
        let mut state = self.state();
        let epoch = state.epoch;
        let circuit = state.circuits.entry(account.to_owned()).or_default();
        let probe = circuit.failures > 0;
        let waits = probe && circuit.retry.is_some_and(|at| Instant::now() < at);
        if circuit.probing {
            state.counts.recovery_deferrals += 1;
            return None;
        }
        if waits {
            state.counts.cooldown_requests += 1;
            return None;
        }
        circuit.probing = probe;
        state.counts.recovery_attempts += u64::from(probe);
        Some(Lease {
            owner: self.clone(),
            key: (account.to_owned(), session.to_owned()),
            epoch,
            probe,
        })
    }
}

/// One request's use of a chat's connection.
pub(crate) struct Lease {
    owner: Arc<Sockets>,
    key: Key,
    epoch: u64,
    /// This request decides whether connections work again.
    probe: bool,
}
impl Drop for Lease {
    fn drop(&mut self) {
        // Neither worked nor failed: try again after another pause.
        if self.probe {
            self.settle(|circuit| circuit.pause());
        }
    }
}
impl Lease {
    fn settle(&mut self, change: impl FnOnce(&mut Circuit)) {
        let mut state = self.owner.state();
        if state.epoch == self.epoch
            && let Some(circuit) = state.circuits.get_mut(&self.key.0)
        {
            if self.probe {
                circuit.probing = false;
            }
            change(circuit);
        }
        drop(state);
        self.probe = false;
    }
    /// The chat's connection, or a new one.
    pub async fn open(&self, access: &Access) -> Option<Live> {
        let kept = self.owner.state().idle.remove(&self.key);
        if let Some((mut live, _)) = kept
            && live.created.elapsed() < MAX_AGE
        {
            live.reused = true;
            self.owner.state().counts.connections_reused += 1;
            return Some(live);
        }
        let live = tokio::time::timeout(CONNECT, Live::connect(&self.owner.url, access, &self.key.1))
            .await
            .ok()??;
        self.owner.state().counts.connections_created += 1;
        Some(live)
    }
    /// Count a request that goes out on the connection.
    pub fn sent(&self, message: &str) {
        let counts = &mut self.owner.state().counts;
        counts.requests += 1;
        // The exchange it continues is named only in the message itself.
        counts.delta_requests += u64::from(message.contains("\"previous_response_id\":"));
    }
    /// The request goes out over SSE instead.
    pub fn fell_back(&self) {
        self.owner.state().counts.sse_fallbacks += 1;
    }
    pub fn failed(&mut self) {
        self.owner.state().counts.websocket_failures += 1;
        self.settle(|circuit| {
            circuit.failures = (circuit.failures + 1).min(20);
            circuit.pause();
        });
    }
    /// Keep the connection for the chat's next request.
    pub fn keep(&self, live: Live) {
        let mut state = self.owner.state();
        if state.epoch != self.epoch {
            return;
        }
        if state.idle.len() >= SESSIONS && !state.idle.contains_key(&self.key) {
            let oldest = state.idle.iter().min_by_key(|(_, (_, parked))| *parked);
            if let Some(key) = oldest.map(|(key, _)| key.clone()) {
                state.idle.remove(&key);
            }
        }
        state.parked += 1;
        let parked = state.parked;
        state.idle.insert(self.key.clone(), (live, parked));
        drop(state);
        let (owner, key) = (Arc::downgrade(&self.owner), self.key.clone());
        tokio::spawn(async move {
            tokio::time::sleep(IDLE).await;
            let Some(owner) = owner.upgrade() else { return };
            let mut state = owner.state();
            if state.idle.get(&key).is_some_and(|(_, at)| *at == parked) {
                state.idle.remove(&key);
            }
        });
    }
    /// The answer is complete. `items` is how the next request will repeat it.
    pub fn done(mut self, mut live: Live, body: Value, response: Option<String>, items: Vec<Value>) {
        if self.probe {
            self.owner.state().counts.recovery_successes += 1;
        }
        self.settle(|circuit| *circuit = Circuit::default());
        live.last = response.map(|response| Exchange { request: body, response, items });
        self.keep(live);
    }
}

/// The code of an error event, before anything else reads it.
pub(crate) fn error_code(event: &str) -> Option<String> {
    let event: Value = serde_json::from_str(event).ok()?;
    if !matches!(event["type"].as_str(), Some("error" | "response.failed")) {
        return None;
    }
    ["/error/code", "/response/error/code", "/code"]
        .iter()
        .find_map(|at| event.pointer(at)?.as_str())
        .map(str::to_owned)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_hdr_async;

    type Script = Vec<Vec<Value>>;
    /// A service that answers the n-th message with the n-th script entry and
    /// closes the connection after an empty one.
    pub(crate) async fn service(script: Script) -> (Arc<Sockets>, Arc<Mutex<Vec<(usize, Value)>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/responses", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            let script = Arc::new(Mutex::new(script.into_iter()));
            // Counts handshakes: something on the machine may look at any new port.
            let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            while let Ok((stream, _)) = listener.accept().await {
                let (script, log, count) = (script.clone(), log.clone(), count.clone());
                tokio::spawn(async move {
                    #[allow(clippy::result_large_err, reason = "the handshake callback's own type")]
                    let advertise = |_: &_, mut response: tokio_tungstenite::tungstenite::handshake::server::Response| {
                        response.headers_mut().insert("x-codex-websocket-max-message-bytes", "4000".parse().unwrap());
                        Ok(response)
                    };
                    let Ok(mut socket) = accept_hdr_async(stream, advertise).await else { return };
                    let connection = count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    while let Some(Ok(Message::Text(text))) = socket.next().await {
                        log.lock().unwrap().push((connection, serde_json::from_str(&text).unwrap()));
                        let events = script.lock().unwrap().next().unwrap_or_default();
                        if events.is_empty() {
                            let _ = socket.close(None).await;
                            return;
                        }
                        for event in events {
                            let _ = socket.send(Message::text(event.to_string())).await;
                        }
                    }
                });
            }
        });
        (Arc::new(Sockets::at(&url)), seen)
    }
    fn access() -> Access {
        Access { id: "slot".into(), account_id: "account".into(), token: "fixture".into() }
    }

    #[test]
    fn only_a_continued_request_sends_less() {
        let exchange = Exchange {
            request: json!({"model":"m","input":[1,2],"max_output_tokens":5}),
            response: "resp_1".into(),
            items: vec![json!("answer")],
        };
        let added = |body: Value| exchange.added(&body).map(<[Value]>::to_vec);
        assert_eq!(added(json!({"model":"m","input":[1,2,"answer",3]})), Some(vec![json!(3)]));
        assert_eq!(added(json!({"model":"m","input":[1,2,3]})), None);
        assert_eq!(added(json!({"model":"m","input":[1]})), None);
        assert_eq!(added(json!({"model":"other","input":[1,2,"answer",3]})), None);
        assert_eq!(added(json!({"model":"m","tools":[],"input":[1,2,"answer",3]})), None);
    }

    // tests/subscription-connection.test.mjs
    #[tokio::test]
    async fn failures_pause_connections_and_one_request_probes() {
        let sockets = Arc::new(Sockets::at("http://127.0.0.1:1/"));
        let mut lease = sockets.lease("chat", "account").unwrap();
        assert!(lease.open(&access()).await.is_none());
        lease.failed();
        drop(lease);
        assert!(sockets.lease("chat", "account").is_none(), "paused");
        assert!(sockets.lease("chat", "another").is_some(), "another account is not");
        let expire = || sockets.state().circuits.get_mut("account").unwrap().retry = None;
        expire();
        let probe = sockets.lease("chat", "account").unwrap();
        assert!(sockets.lease("other", "account").is_none(), "one probe at a time");
        drop(probe);
        assert!(sockets.lease("chat", "account").is_none(), "an undecided probe waits again");
        expire();
        let mut probe = sockets.lease("chat", "account").unwrap();
        probe.failed();
        assert_eq!(sockets.state().circuits["account"].failures, 2);
        let counts = json!(sockets.counts());
        for (key, count) in
            [("websocketFailures", 2), ("recoveryAttempts", 2), ("recoveryDeferrals", 1), ("cooldownRequests", 2)]
        {
            assert_eq!(counts[key], count, "{key}");
        }
        sockets.clear();
        assert!(sockets.lease("chat", "account").is_some());
    }

    #[tokio::test]
    async fn a_chat_reuses_its_connection_and_respects_the_size_limit() {
        let ok = vec![json!({"type":"fixture"})];
        let (sockets, seen) = service(vec![ok.clone(), ok]).await;
        for input in [json!([1]), json!([1, 2])] {
            let lease = sockets.lease("chat", "account").unwrap();
            let mut live = lease.open(&access()).await.unwrap();
            let body = json!({"model":"m","input":input});
            assert!(live.message(&json!({"input":"x".repeat(5000)})).is_none());
            let message = live.message(&body).unwrap();
            assert!(live.send(message).await);
            assert!(live.next().await.unwrap().contains("fixture"));
            lease.done(live, body, Some("resp_1".into()), vec![]);
        }
        let counts = json!(sockets.counts());
        assert_eq!((&counts["connectionsCreated"], &counts["connectionsReused"]), (&json!(1), &json!(1)));
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], (0, json!({"type":"response.create","model":"m","input":[1]})));
        assert_eq!(
            seen[1],
            (0, json!({"type":"response.create","model":"m","input":[2],"previous_response_id":"resp_1"}))
        );
    }
}
