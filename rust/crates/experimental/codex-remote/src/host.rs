//! One phone's connection: its requests go to DSH, DSH's questions go to it.
//! Messages are JSON-RPC without the `jsonrpc` field.
use crate::rpc::{Fault, METHOD_NOT_FOUND, log, warn};
use async_trait::async_trait;
use futures::{StreamExt, stream::FuturesUnordered};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

type Sent = oneshot::Sender<Result<(), Fault>>;
/// A message for the phone, and who waits to hear it was sent.
pub struct Outgoing {
    pub message: Value,
    pub sent: Option<Sent>,
}

struct Line {
    id: String,
    client: Option<String>,
    out: mpsc::UnboundedSender<Outgoing>,
    waiting: Mutex<HashMap<String, oneshot::Sender<Result<Value, Fault>>>>,
    closed: CancellationToken,
}
/// A phone's live connection. Two clones are equal when they are one connection.
#[derive(Clone)]
pub struct Phone(Arc<Line>);
impl PartialEq for Phone {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Phone {
    pub fn new(id: impl Into<String>, client: Option<String>, out: mpsc::UnboundedSender<Outgoing>) -> Self {
        Self(Arc::new(Line {
            id: id.into(),
            client: client.filter(|client| !client.is_empty()),
            out,
            waiting: Mutex::default(),
            closed: CancellationToken::new(),
        }))
    }
    pub fn id(&self) -> &str {
        &self.0.id
    }
    /// The phone itself, which outlives its connections.
    pub fn client(&self) -> Option<&str> {
        self.0.client.as_deref()
    }
    pub fn gone(&self) -> bool {
        self.0.closed.is_cancelled()
    }
    /// Nothing more reaches it.
    pub(crate) fn leave(&self) {
        self.0.closed.cancel();
    }
    /// Send in call order; a phone that is away gets it when it returns.
    pub fn notify(&self, method: &str, params: Value) {
        let _ = self.0.out.send(Outgoing { message: json!({ "method": method, "params": params }), sent: None });
    }
    fn answer(&self, message: Value) {
        let _ = self.0.out.send(Outgoing { message, sent: None });
    }
    /// Ask the phone something; it must be connected to be asked.
    pub async fn ask(&self, method: &str, params: Value, stop: &CancellationToken) -> Result<Value, Fault> {
        let id = format!("s{}", crate::turns::new_id());
        let (answer, answered) = oneshot::channel();
        let (sent, sending) = oneshot::channel();
        self.0.waiting.lock().unwrap().insert(id.clone(), answer);
        let _held = Waiting(self, &id);
        let message = json!({ "id": id, "method": method, "params": params });
        let lost = || Fault::rpc(crate::rpc::CANCELLED, "Client disconnected");
        self.0.out.send(Outgoing { message, sent: Some(sent) }).map_err(|_| lost())?;
        let ask = async {
            sending.await.map_err(|_| lost())??;
            answered.await.map_err(|_| lost())?
        };
        tokio::select! {
            biased;
            _ = stop.cancelled() => Err(Fault::cancelled()),
            _ = self.0.closed.cancelled() => Err(lost()),
            answer = ask => answer,
        }
    }
}
struct Waiting<'a>(&'a Phone, &'a str);
impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.0.waiting.lock().unwrap().remove(self.1);
    }
}

/// What a phone can ask of DSH.
#[async_trait]
pub trait Methods: Send + Sync + 'static {
    /// `None` is a method DSH does not have.
    async fn call(&self, method: &str, params: &Value, phone: &Phone, stop: &CancellationToken)
    -> Option<Result<Value, Fault>>;
    /// The phone has introduced itself, and is not just a probe of the relay.
    fn opened(&self, _phone: &Phone) {}
    fn closed(&self, _phone: &Phone) {}
}

pub struct Host {
    methods: Arc<dyn Methods>,
    /// The phone behind each connection that introduced itself.
    present: Mutex<HashMap<String, String>>,
}
impl Host {
    pub fn new(methods: Arc<dyn Methods>) -> Arc<Self> {
        Arc::new(Self { methods, present: Mutex::default() })
    }
    /// How many phones are connected, however many connections each has.
    pub fn phones(&self) -> usize {
        self.present.lock().unwrap().values().collect::<HashSet<_>>().len()
    }
    pub fn serve(self: &Arc<Self>, phone: Phone) -> Connection {
        let (requests, queue) = mpsc::unbounded_channel();
        tokio::spawn(run(self.clone(), phone.clone(), queue));
        Connection { host: self.clone(), phone, requests, active: AtomicBool::new(false) }
    }
}

pub struct Connection {
    host: Arc<Host>,
    phone: Phone,
    requests: mpsc::UnboundedSender<Value>,
    active: AtomicBool,
}
impl Connection {
    fn mark_active(&self) {
        if !self.active.swap(true, Ordering::Relaxed) {
            let line = &self.phone.0;
            let client = line.client.clone().unwrap_or_else(|| line.id.clone());
            log("client handshake confirmed", json!({ "clientId": client }));
            self.host.present.lock().unwrap().insert(line.id.clone(), client);
            self.host.methods.opened(&self.phone);
        }
    }
    pub fn receive(&self, message: Value) {
        let id = message.get("id").filter(|id| !id.is_null());
        let Some(method) = message["method"].as_str() else {
            let waiting = id.and_then(Value::as_str).and_then(|id| self.phone.0.waiting.lock().unwrap().remove(id));
            if let Some(waiting) = waiting {
                let error = &message["error"];
                let _ = waiting.send(if error.is_null() {
                    Ok(message["result"].clone())
                } else {
                    let text = error["message"].as_str().unwrap_or("Request failed");
                    Err(Fault::rpc(error["code"].as_i64().unwrap_or(crate::rpc::INTERNAL), text))
                });
            }
            return;
        };
        // The relay looks in with `initialize` alone, and older apps never
        // confirm it: any other request counts as an introduction too.
        if if id.is_some() { method != "initialize" } else { method == "initialized" } {
            self.mark_active();
        }
        if id.is_some() {
            let _ = self.requests.send(message);
        }
    }
    pub fn close(&self) {
        if !self.phone.0.closed.is_cancelled() {
            self.phone.0.closed.cancel();
            self.host.present.lock().unwrap().remove(&self.phone.0.id);
            log("client disconnected", json!({ "clientId": self.phone.0.id }));
            self.host.methods.closed(&self.phone);
        }
    }
}
impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}

/// Run a phone's requests side by side, each started in the order it came. What
/// was started is finished even when the phone goes.
async fn run(host: Arc<Host>, phone: Phone, mut queue: mpsc::UnboundedReceiver<Value>) {
    let mut running = FuturesUnordered::new();
    loop {
        tokio::select! {
            biased;
            _ = phone.0.closed.cancelled() => break,
            Some(()) = running.next(), if !running.is_empty() => {}
            request = queue.recv() => match request {
                Some(request) => running.push(handle(&host, &phone, request)),
                None => break,
            },
        }
    }
    while running.next().await.is_some() {}
}
async fn handle(host: &Host, phone: &Phone, request: Value) {
    let (id, method, started) = (&request["id"], request["method"].as_str().unwrap_or(""), Instant::now());
    let known = || json!({ "method": method, "requestId": id, "clientId": phone.0.id, "threadId": request["params"]["threadId"] });
    log("request received", known());
    let result = host.methods.call(method, &request["params"], phone, &phone.0.closed).await;
    let mut facts = known();
    facts["ms"] = json!(started.elapsed().as_millis() as u64);
    let error = match result {
        Some(Ok(value)) => {
            log("request completed", facts);
            return phone.answer(json!({ "id": id, "result": if value.is_null() { json!({}) } else { value } }));
        }
        Some(Err(fault)) => fault,
        None => Fault::rpc(METHOD_NOT_FOUND, format!("Method not found: {method}")),
    };
    facts["code"] = error.code();
    warn("request failed", facts);
    phone.answer(json!({ "id": id, "error": error.answer() }));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::time::Duration;
    struct Echo;
    #[async_trait]
    impl Methods for Echo {
        async fn call(&self, method: &str, params: &Value, phone: &Phone, stop: &CancellationToken) -> Option<Result<Value, Fault>> {
            Some(match method {
                "echo" => Ok(json!({ "echoed": params["value"] })),
                "boom" => Err(Fault::host("EIO", "secret internals")),
                "denied" => Err(Fault::invalid("bad input")),
                "nothing" => Ok(Value::Null),
                "ask" => phone.ask("approve", json!({ "command": "ls" }), stop).await.map(|answer| json!({ "answer": answer })),
                _ => return None,
            })
        }
    }
    pub(crate) fn phone(id: &str, client: &str) -> (Phone, mpsc::UnboundedReceiver<Outgoing>) {
        let (out, sent) = mpsc::unbounded_channel();
        (Phone::new(id, Some(client.into()), out), sent)
    }
    async fn next(sent: &mut mpsc::UnboundedReceiver<Outgoing>) -> Value {
        let outgoing = tokio::time::timeout(Duration::from_secs(5), sent.recv()).await.unwrap().unwrap();
        if let Some(sent) = outgoing.sent {
            sent.send(Ok(())).unwrap();
        }
        outgoing.message
    }
    #[tokio::test]
    async fn requests_errors_and_answers_find_their_way() {
        let (phone, mut sent) = phone("a/1", "a");
        let line = Host::new(Arc::new(Echo)).serve(phone.clone());
        for (id, method) in [(1, "echo"), (2, "boom"), (3, "denied"), (4, "missing"), (5, "nothing")] {
            line.receive(json!({ "id": id, "method": method, "params": { "value": 7 } }));
        }
        assert_eq!(next(&mut sent).await, json!({"id": 1, "result": {"echoed": 7}}));
        assert_eq!(next(&mut sent).await, json!({"id": 2, "error": {"code": -32603, "message": "Request failed"}}));
        assert_eq!(next(&mut sent).await["error"]["message"], "bad input");
        assert_eq!(next(&mut sent).await["error"]["code"], -32601);
        assert_eq!(next(&mut sent).await, json!({"id": 5, "result": {}}));
        line.receive(json!({ "id": 6, "method": "ask" }));
        let question = next(&mut sent).await;
        assert_eq!((&question["method"], &question["params"]["command"]), (&json!("approve"), &json!("ls")));
        line.receive(json!({ "id": question["id"], "result": { "decision": "accept" } }));
        assert_eq!(next(&mut sent).await["result"], json!({"answer": {"decision": "accept"}}));
        assert!(phone.0.waiting.lock().unwrap().is_empty());
    }
    #[tokio::test]
    async fn a_question_ends_with_its_phone() {
        let (phone, mut sent) = phone("a/1", "a");
        let line = Host::new(Arc::new(Echo)).serve(phone.clone());
        let asking = tokio::spawn({
            let phone = phone.clone();
            async move { phone.ask("approve", json!({}), &CancellationToken::new()).await }
        });
        next(&mut sent).await;
        line.close();
        assert_eq!(asking.await.unwrap().unwrap_err().message(), "Client disconnected");
        assert!(phone.gone());
    }
    #[tokio::test]
    async fn phones_are_counted_once_and_only_after_they_introduce_themselves() {
        let host = Host::new(Arc::new(Echo));
        let open = |id: &str, client: &str| host.serve(phone(id, client).0);
        let (probe, first, second, older) = (open("probe/1", "probe"), open("a/1", "a"), open("a/2", "a"), open("old/1", "old"));
        for line in [&probe, &first, &second, &older] {
            line.receive(json!({ "id": 1, "method": "initialize" }));
        }
        assert_eq!(host.phones(), 0);
        first.receive(json!({ "method": "initialized" }));
        second.receive(json!({ "method": "initialized" }));
        assert_eq!(host.phones(), 1);
        older.receive(json!({ "id": 2, "method": "ping" }));
        assert_eq!(host.phones(), 2);
        first.close();
        assert_eq!(host.phones(), 2);
        second.close();
        older.close();
        assert_eq!(host.phones(), 0);
    }
}
