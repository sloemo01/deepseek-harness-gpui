//! This Mac's line to ChatGPT's Remote Control relay: it signs the Mac up,
//! hands out pairing codes and carries phones' messages both ways. The Mac
//! always calls out; nothing here listens, and nothing is contacted before
//! [`Relay::enable`] or a pairing.
use crate::{
    host::{Connection, Host, Outgoing, Phone},
    rpc::{Fault, digest, log, warn},
    turns::new_id,
};
use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, Utc};
use futures::{Sink, SinkExt, Stream, StreamExt};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::{
    sync::{Mutex as AsyncMutex, mpsc, oneshot},
    task::JoinHandle,
    time::Instant,
};
use tokio_util::sync::CancellationToken;
use url::Url;

pub const BASE: &str = "https://chatgpt.com/backend-api/";
const PROTOCOL: &str = "3";
const FRAME: usize = 150 * 1024;
const CHUNK: usize = 100 * 1024;
const MESSAGE: usize = 100 * 1024 * 1024;
const CHUNKS: u64 = 1024;
const REQUEST: Duration = Duration::from_secs(30);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);
const RETRY_SPREAD: Duration = Duration::from_secs(30);
/// How long the relay may keep refusing this Mac's id before it takes a new one.
const CONFLICT: Duration = Duration::from_secs(15 * 60);
const REFRESH_EARLY: i64 = 5 * 60 * 1000;
const PING: Duration = Duration::from_secs(10);
const SILENCE: Duration = Duration::from_secs(60);
/// A connection that lasted this long was a good one.
const STABLE: Duration = Duration::from_secs(60);
const CLIENT_IDLE: Duration = Duration::from_secs(10 * 60);
const KEEP_UNREAD: Duration = Duration::from_secs(30 * 60);
const KEEP_ITEMS: usize = 2000;
const KEEP_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone)]
pub struct Credentials {
    pub access: String,
    pub account: String,
}
pub struct Request {
    pub method: &'static str,
    pub url: Url,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Value>,
}
#[derive(Default)]
pub struct Response {
    pub status: u16,
    pub retry_after: Option<String>,
    pub location: Option<String>,
    /// The answer's JSON, or its text when it is none.
    pub body: Value,
}
#[derive(Debug, PartialEq)]
pub enum Frame {
    Text(String),
    Ping,
    Pong,
}
pub struct Socket {
    pub out: Pin<Box<dyn Sink<Frame, Error = String> + Send>>,
    pub frames: Pin<Box<dyn Stream<Item = Result<Frame, String>> + Send>>,
}
/// A connection the other side turned down, or that never came about.
pub struct Refusal {
    pub status: Option<u16>,
    pub retry_after: Option<String>,
    pub message: String,
}
/// The way out to ChatGPT, with the app's own sign-in and proxy settings.
#[async_trait]
pub trait Net: Send + Sync + 'static {
    async fn credentials(&self) -> Option<Credentials>;
    async fn request(&self, request: Request) -> Result<Response, String>;
    async fn connect(&self, url: Url, headers: Vec<(&'static str, String)>) -> Result<Socket, Refusal>;
    /// Put `data` at an address made for it alone, without the account's sign-in.
    async fn upload(&self, url: Url, headers: Vec<(&'static str, String)>, data: Vec<u8>) -> Result<u16, String>;
}

#[derive(Debug)]
pub struct Failure {
    pub code: &'static str,
    pub message: String,
    status: Option<u16>,
    retry: Option<Duration>,
}
impl Failure {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), status: None, retry: None }
    }
    fn refused(status: u16, retry_after: Option<String>, other: &'static str, message: String) -> Self {
        let code = if matches!(status, 401 | 403) { "unauthorized" } else { other };
        let retry = retry_after.filter(|_| status == 429 || status >= 500).and_then(|text| retry_in(&text, Utc::now()));
        Self { code, message, status: Some(status), retry }
    }
}
fn unexpected(what: &str) -> Failure {
    Failure::new("bad-response", format!("Remote Control returned an unexpected {what}"))
}
fn not_signed_in() -> Failure {
    Failure::new("not-signed-in", "ChatGPT subscription is not signed in")
}

/// How long a server asked us to wait, as seconds or as a date.
fn retry_in(text: &str, now: DateTime<Utc>) -> Option<Duration> {
    if let Ok(seconds) = text.trim().parse::<f64>() {
        return Duration::try_from_secs_f64(seconds.clamp(0.0, 86_400.0)).ok();
    }
    let date = DateTime::parse_from_rfc2822(text).ok()?;
    Some((date.with_timezone(&Utc) - now).to_std().unwrap_or_default())
}

struct Endpoints(Url);
impl Endpoints {
    fn new(base: &str) -> Result<Self, Failure> {
        let refuse = || Failure::new("unsupported-host", "Remote Control only talks to chatgpt.com");
        let mut root = Url::parse(base).map_err(|_| refuse())?;
        let host = root.host_str().unwrap_or("");
        let ours = root.scheme() == "https" && (host == "chatgpt.com" || host.ends_with(".chatgpt.com"));
        let here = root.scheme() == "http" && matches!(host, "localhost" | "127.0.0.1" | "[::1]");
        if !ours && !here {
            return Err(refuse());
        }
        if !root.path().ends_with('/') {
            root.set_path(&format!("{}/", root.path()));
        }
        Ok(Self(root))
    }
    fn at(&self, path: &str) -> Url {
        self.0.join(&format!("wham/remote/control/{path}")).expect("a fixed path under a checked address")
    }
    fn socket(&self) -> Url {
        let mut url = self.at("server");
        let _ = url.set_scheme(if self.0.scheme() == "https" { "wss" } else { "ws" });
        url
    }
    fn clients(&self, environment: &str, client: Option<&str>) -> Url {
        let mut url = self.at("environments");
        url.path_segments_mut().expect("an http address has a path").push(environment).push("clients").extend(client);
        url
    }
}

#[derive(Clone)]
struct Enrollment {
    environment: String,
    server: String,
    token: String,
    /// When the token runs out, in milliseconds.
    expires: i64,
}
fn enrollment(value: &Value) -> Result<Enrollment, Failure> {
    let text = |key: &str| value[key].as_str().filter(|text| !text.is_empty()).map(str::to_owned);
    let read = || {
        Some(Enrollment {
            environment: text("environment_id")?,
            server: text("server_id")?,
            token: text("remote_control_token")?,
            expires: date(&value["expires_at"])?,
        })
    };
    read().ok_or_else(|| unexpected("enrollment"))
}
fn date(value: &Value) -> Option<i64> {
    Some(DateTime::parse_from_rfc3339(value.as_str()?).ok()?.timestamp_millis())
}

/// Who this Mac is to the relay. The file only says "the same machine as
/// before", and which account signed it up; it holds no secret.
#[derive(Default)]
struct Identity {
    installation: String,
    saved: Option<[String; 3]>,
    current: Option<Enrollment>,
}
impl Identity {
    fn load(&mut self, file: &PathBuf) -> Result<(), Failure> {
        if !self.installation.is_empty() {
            return Ok(());
        }
        let value = match std::fs::read(file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Value::Null,
            Err(error) => return Err(Failure::new("state", error.to_string())),
        };
        match value["installationId"].as_str().filter(|id| uuid::Uuid::parse_str(id).is_ok()) {
            Some(id) => {
                self.installation = id.into();
                let held = ["accountKey", "serverId", "environmentId"]
                    .map(|key| value["enrollment"][key].as_str().unwrap_or("").to_owned());
                let whole = held.iter().all(|text| !text.is_empty() && text.len() <= 256) && held[0].len() == 64;
                self.saved = whole.then_some(held);
                Ok(())
            }
            None => self.renew(file),
        }
    }
    fn renew(&mut self, file: &PathBuf) -> Result<(), Failure> {
        *self = Self { installation: new_id(), ..Self::default() };
        self.store(file)
    }
    fn store(&self, file: &PathBuf) -> Result<(), Failure> {
        let enrollment = self.saved.as_ref().map(|[account, server, environment]| {
            json!({ "accountKey": account, "serverId": server, "environmentId": environment })
        });
        let value = json!({ "installationId": self.installation, "enrollment": enrollment });
        let write = || {
            std::fs::create_dir_all(file.parent().unwrap_or(file))?;
            let temporary = file.with_extension("tmp");
            std::fs::write(&temporary, format!("{value}\n"))?;
            std::fs::rename(temporary, file)
        };
        write().map_err(|error: std::io::Error| Failure::new("state", error.to_string()))
    }
}

type Key = (String, String);
type Writer = mpsc::UnboundedSender<(String, oneshot::Sender<()>)>;
struct Unread {
    sequence: u64,
    segment: u64,
    text: String,
}
/// One phone connection. What it was sent stays until it says it has it, so a
/// short drop of the line loses nothing.
struct Client {
    connection: Connection,
    closed: CancellationToken,
    active: Instant,
    heard: Option<i64>,
    sequence: u64,
    unread: VecDeque<Unread>,
    bytes: usize,
    sent: Instant,
}
impl Client {
    fn remember(&mut self, sequence: u64, segment: u64, text: String) {
        self.bytes += text.len();
        self.sent = Instant::now();
        self.unread.push_back(Unread { sequence, segment, text });
        // A phone that stays away reads the conversation again when it returns.
        while self.unread.len() > KEEP_ITEMS || self.bytes > KEEP_BYTES {
            let Some(old) = self.unread.pop_front() else { break };
            self.bytes -= old.text.len();
        }
    }
    fn acknowledge(&mut self, sequence: u64, segment: Option<u64>) {
        let has = |item: &Unread| {
            item.sequence < sequence || item.sequence == sequence && segment.is_none_or(|segment| item.segment <= segment)
        };
        self.unread.retain(|item| !has(item));
        self.bytes = self.unread.iter().map(|item| item.text.len()).sum();
    }
}
struct Assembly {
    parts: Vec<Option<String>>,
    size: u64,
}
#[derive(Default)]
struct Wire {
    /// The open line, if any.
    writer: Option<Writer>,
    clients: HashMap<Key, Client>,
    assemblies: HashMap<(Key, i64), Assembly>,
    /// The relay's place in the phones' messages, given back on the next line.
    cursor: Option<String>,
    status: &'static str,
    connected: Option<Instant>,
    connected_at: Option<i64>,
    error: Option<&'static str>,
    reconnects: u64,
}

pub struct Options {
    pub net: Arc<dyn Net>,
    pub host: Arc<Host>,
    pub file: PathBuf,
    pub name: String,
    pub user_agent: String,
    pub version: String,
    /// [`BASE`], or a stand-in on this machine.
    pub base: String,
}
pub struct Relay {
    options: Options,
    endpoints: Endpoints,
    identity: AsyncMutex<Identity>,
    enrolled: std::sync::atomic::AtomicBool,
    wire: Mutex<Wire>,
    running: AsyncMutex<Option<(CancellationToken, JoinHandle<()>)>>,
}

impl Relay {
    pub fn new(options: Options) -> Result<Arc<Self>, Failure> {
        Ok(Arc::new(Self {
            endpoints: Endpoints::new(&options.base)?,
            options,
            identity: AsyncMutex::default(),
            enrolled: false.into(),
            wire: Mutex::new(Wire { status: "stopped", ..Wire::default() }),
            running: AsyncMutex::default(),
        }))
    }
    fn wire(&self) -> MutexGuard<'_, Wire> {
        self.wire.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    async fn request(&self, request: Request) -> Result<Value, Failure> {
        let response = tokio::time::timeout(REQUEST, self.options.net.request(request))
            .await
            .map_err(|_| Failure::new("timeout", "Remote Control request timed out"))?
            .map_err(|message| Failure::new("network", message))?;
        if !(200..300).contains(&response.status) {
            let message = format!("Remote Control request failed (HTTP {})", response.status);
            return Err(Failure::refused(response.status, response.retry_after, "http-error", message));
        }
        Ok(response.body)
    }
    async fn credentials(&self) -> Result<Credentials, Failure> {
        let found = self.options.net.credentials().await;
        found.filter(|found| !found.access.is_empty() && !found.account.is_empty()).ok_or_else(not_signed_in)
    }
    fn account(&self, credentials: &Credentials) -> Vec<(&'static str, String)> {
        vec![
            ("authorization", format!("Bearer {}", credentials.access)),
            ("chatgpt-account-id", credentials.account.clone()),
            ("user-agent", self.options.user_agent.clone()),
        ]
    }

    /// This Mac's sign-up, renewed shortly before it runs out.
    async fn enrollment(&self) -> Result<(String, Enrollment), Failure> {
        let mut identity = self.identity.lock().await;
        identity.load(&self.options.file)?;
        if let Some(current) = &identity.current
            && current.expires > Utc::now().timestamp_millis() + REFRESH_EARLY
        {
            return Ok((identity.installation.clone(), current.clone()));
        }
        let credentials = self.credentials().await?;
        let account = digest(&credentials.account);
        let ask = |path: &str, body: Value| {
            let mut headers = self.account(&credentials);
            headers.push(("x-codex-installation-id", identity.installation.clone()));
            self.request(Request { method: "POST", url: self.endpoints.at(path), headers, body: Some(body) })
        };
        let mut next = None;
        if let Some([_, server, environment]) = identity.saved.as_ref().filter(|saved| saved[0] == account) {
            let body = json!({ "installation_id": identity.installation, "server_id": server });
            match ask("server/refresh", body).await {
                Ok(value) => {
                    let value = enrollment(&value)?;
                    if value.server != *server || value.environment != *environment {
                        return Err(unexpected("enrollment"));
                    }
                    next = Some(value);
                }
                Err(error) if error.status == Some(404) => {}
                Err(error) => return Err(error),
            }
        }
        let next = match next {
            Some(next) => next,
            None => {
                let arch = match std::env::consts::ARCH {
                    "aarch64" => "arm64",
                    "x86_64" => "x64",
                    other => other,
                };
                let os = if cfg!(target_os = "macos") { "darwin" } else { std::env::consts::OS };
                let body = json!({
                    "app_server_version": self.options.version, "arch": arch, "installation_id": identity.installation,
                    "name": self.options.name, "os": os,
                });
                let value = enrollment(&ask("server/enroll", body).await?)?;
                identity.saved = Some([account, value.server.clone(), value.environment.clone()]);
                if identity.store(&self.options.file).is_err() {
                    warn("could not save the remote registration", Value::Null);
                }
                value
            }
        };
        identity.current = Some(next.clone());
        self.enrolled.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok((identity.installation.clone(), next))
    }
    async fn forget(&self, saved: bool) {
        let mut identity = self.identity.lock().await;
        identity.current = None;
        if saved {
            identity.saved = None;
        }
        self.enrolled.store(false, std::sync::atomic::Ordering::Relaxed);
    }

    async fn pairing_request(&self, path: &str, body: Value) -> Result<(Enrollment, Value), Failure> {
        let (_, current) = self.enrollment().await?;
        let headers =
            vec![("authorization", format!("Bearer {}", current.token)), ("user-agent", self.options.user_agent.clone())];
        let request = Request { method: "POST", url: self.endpoints.at(path), headers, body: Some(body) };
        Ok((current, self.request(request).await?))
    }
    /// A pairing code for a QR, and the one to type by hand.
    pub async fn pair(&self) -> Result<Value, Failure> {
        let (current, value) = self.pairing_request("server/pair", json!({ "manual_code": true })).await?;
        let code = value["pairing_code"].as_str().filter(|code| !code.is_empty());
        let ours = value["server_id"] == current.server
            && (value["environment_id"].is_null() || value["environment_id"] == current.environment);
        match (code, ours, date(&value["expires_at"])) {
            (Some(code), true, Some(expires)) => {
                let manual = value["manual_pairing_code"].as_str().filter(|code| !code.is_empty());
                Ok(json!({ "pairingCode": code, "manualCode": manual, "expiresAt": expires }))
            }
            _ => Err(unexpected("pairing")),
        }
    }
    /// Whether a phone has used this code.
    pub async fn pairing_status(&self, code: &str) -> Result<Value, Failure> {
        if code.is_empty() || code.len() > 2048 {
            return Err(Failure::new("bad-request", "A pairing code is required"));
        }
        let (_, value) = self.pairing_request("server/pair/status", json!({ "pairing_code": code })).await?;
        value["claimed"].as_bool().map(|claimed| json!({ "claimed": claimed })).ok_or_else(|| unexpected("pairing status"))
    }
    async fn clients_request(&self, method: &'static str, client: Option<&str>) -> Result<Value, Failure> {
        let (_, current) = self.enrollment().await?;
        let headers = self.account(&self.credentials().await?);
        self.request(Request { method, url: self.endpoints.clients(&current.environment, client), headers, body: None }).await
    }
    /// The phones paired with this Mac.
    pub async fn clients(&self) -> Result<Value, Failure> {
        let value = self.clients_request("GET", None).await?;
        let items = value["items"].as_array().into_iter().flatten();
        Ok(items
            .filter_map(|item| {
                let text = |key: &str| item[key].as_str().filter(|text| !text.is_empty());
                Some(json!({
                    "clientId": text("client_id")?, "name": text("display_name").or(text("device_model")),
                    "platform": text("platform"), "osVersion": text("os_version"), "appVersion": text("app_version"),
                    "lastSeenAt": date(&item["last_seen_at"]),
                }))
            })
            .collect())
    }
    /// Remove a paired phone; it has to be paired again to come back.
    pub async fn revoke(&self, client: &str) -> Result<Value, Failure> {
        if client.is_empty() || client.len() > 200 {
            return Err(Failure::new("bad-request", "A client id is required"));
        }
        self.clients_request("DELETE", Some(client)).await?;
        self.close(client, None);
        self.clients().await
    }

    pub fn status(&self) -> Value {
        let wire = self.wire();
        json!({
            "status": wire.status, "connectedAt": wire.connected_at, "lastError": wire.error, "reconnects": wire.reconnects,
            "enrolled": self.enrolled.load(std::sync::atomic::Ordering::Relaxed), "clients": wire.clients.len(),
            "phones": self.options.host.phones(),
        })
    }
    pub async fn enable(self: &Arc<Self>) {
        let mut running = self.running.lock().await;
        if running.as_ref().is_some_and(|(_, task)| !task.is_finished()) {
            return;
        }
        self.wire().status = "connecting";
        let (stop, relay) = (CancellationToken::new(), self.clone());
        let task = tokio::spawn({
            let stop = stop.clone();
            async move {
                relay.stay_connected(&stop).await;
                let mut wire = relay.wire();
                if wire.status != "error" {
                    wire.status = "stopped";
                }
            }
        });
        *running = Some((stop, task));
    }
    pub async fn disable(&self) {
        let mut running = self.running.lock().await;
        if let Some((stop, task)) = running.take() {
            stop.cancel();
            let _ = task.await;
        }
        self.reset();
        self.wire().status = "stopped";
    }
    fn reset(&self) {
        let mut wire = self.wire();
        wire.assemblies.clear();
        let clients = std::mem::take(&mut wire.clients);
        drop(wire);
        close(clients.into_values());
    }
    fn close(&self, client: &str, stream: Option<&str>) {
        let mut wire = self.wire();
        let gone = |key: &Key| key.0 == client && stream.is_none_or(|stream| key.1 == stream);
        let clients: Vec<_> = wire.clients.extract_if(|key, _| gone(key)).map(|(_, client)| client).collect();
        drop(wire);
        close(clients);
    }

    /// Send one message of a connection, in pieces when it is large. A question
    /// only makes sense while the phone is there; all else waits for it.
    async fn send(&self, key: &Key, message: &Value) -> Result<(), Fault> {
        let away = || Fault::internal("Remote Control is not connected");
        let question = message.get("method").is_some() && message.get("id").is_some();
        let sequence = {
            let mut wire = self.wire();
            if question && wire.writer.is_none() {
                return Err(away());
            }
            let client = wire.clients.get_mut(key).ok_or_else(away)?;
            client.sequence += 1;
            client.sequence
        };
        let put = async |segment: u64, text: String| {
            let sent = {
                let mut wire = self.wire();
                let (sent, sending) = oneshot::channel();
                let written = wire.writer.as_ref().is_some_and(|writer| writer.send((text.clone(), sent)).is_ok());
                if !question && let Some(client) = wire.clients.get_mut(key) {
                    client.remember(sequence, segment, text);
                }
                written.then_some(sending)
            };
            let arrived = match sent {
                Some(sending) => sending.await.is_ok(),
                None => false,
            };
            if arrived || !question { Ok(()) } else { Err(away()) }
        };
        let (client, stream) = key;
        let envelope = json!({ "client_id": client, "message": message, "seq_id": sequence, "stream_id": stream, "type": "server_message" });
        let text = envelope.to_string();
        if text.len() <= FRAME {
            return put(0, text).await;
        }
        drop(text);
        let bytes = message.to_string().into_bytes();
        if bytes.len() > MESSAGE {
            return Err(Fault::internal("Remote Control message is too large"));
        }
        let count = bytes.len().div_ceil(CHUNK);
        for (segment, chunk) in bytes.chunks(CHUNK).enumerate() {
            let text = json!({
                "client_id": client, "message_chunk_base64": STANDARD.encode(chunk), "message_size_bytes": bytes.len(),
                "segment_count": count, "segment_id": segment, "seq_id": sequence, "stream_id": stream,
                "type": "server_message_chunk",
            });
            put(segment as u64, text.to_string()).await?;
        }
        log("chunked send completed", json!({ "clientId": client, "bytes": bytes.len(), "segments": count }));
        Ok(())
    }

    fn open(self: &Arc<Self>, key: &Key) -> Client {
        let (out, mut queue) = mpsc::unbounded_channel::<Outgoing>();
        let phone = Phone::new(format!("{}/{}", key.0, key.1), Some(key.0.clone()), out);
        let (closed, relay, name) = (CancellationToken::new(), Arc::downgrade(self), key.clone());
        let ends = closed.clone();
        tokio::spawn(async move {
            loop {
                let Outgoing { message, sent } = tokio::select! {
                    biased;
                    _ = ends.cancelled() => return,
                    next = queue.recv() => match next { Some(next) => next, None => return },
                };
                let Some(relay) = relay.upgrade() else { return };
                let result = tokio::select! {
                    biased;
                    _ = ends.cancelled() => return,
                    result = relay.send(&name, &message) => result,
                };
                if let Some(sent) = sent {
                    let _ = sent.send(result);
                }
            }
        });
        log("client stream opened", json!({ "clientId": key.0 }));
        let now = Instant::now();
        Client {
            connection: self.options.host.serve(phone),
            closed,
            active: now,
            heard: None,
            sequence: 0,
            unread: VecDeque::new(),
            bytes: 0,
            sent: now,
        }
    }
    /// Hand a phone's message to its connection. Only `initialize` opens one: a
    /// message on a connection this host does not know is dropped, and the
    /// phone's next ping tells it to introduce itself again.
    fn deliver(self: &Arc<Self>, key: Key, sequence: Option<i64>, message: Value) {
        let starts = message["method"] == "initialize" && !message["id"].is_null();
        let mut wire = self.wire();
        let old = if starts { wire.clients.remove(&key) } else { None };
        if starts {
            let client = self.open(&key);
            wire.clients.insert(key.clone(), client);
        }
        if let Some(client) = wire.clients.get_mut(&key) {
            client.active = Instant::now();
            // After a reconnect the relay may repeat what was already handled.
            let repeated = !starts && sequence.is_some_and(|sequence| client.heard.is_some_and(|heard| heard >= sequence));
            if !repeated {
                client.heard = sequence.or(client.heard);
                client.connection.receive(message);
            }
        }
        drop(wire);
        close(old);
    }
    /// The whole message, once its last piece is here.
    fn assemble(&self, key: &Key, envelope: &Value) -> Option<Value> {
        let number = |name: &str| envelope[name].as_u64();
        let place = (key.clone(), envelope["seq_id"].as_i64().unwrap_or(0));
        let mut wire = self.wire();
        let read = || {
            let (count, at, size) = (number("segment_count")?, number("segment_id")?, number("message_size_bytes")?);
            let part = envelope["message_chunk_base64"].as_str()?.to_owned();
            ((1..=CHUNKS).contains(&count) && at < count && (1..=MESSAGE as u64).contains(&size)).then_some((count, at, size, part))
        };
        let Some((count, at, size, part)) = read() else {
            wire.assemblies.remove(&place);
            return None;
        };
        let assembly =
            wire.assemblies.entry(place.clone()).or_insert_with(|| Assembly { parts: vec![None; count as usize], size });
        if assembly.parts.len() as u64 != count || assembly.size != size {
            wire.assemblies.remove(&place);
            return None;
        }
        assembly.parts[at as usize] = Some(part);
        if assembly.parts.iter().any(Option::is_none) {
            return None;
        }
        let assembly = wire.assemblies.remove(&place)?;
        drop(wire);
        let mut bytes = Vec::with_capacity(size as usize);
        for part in assembly.parts.into_iter().flatten() {
            bytes.extend(STANDARD.decode(part).ok()?);
        }
        if bytes.len() as u64 != size { None } else { serde_json::from_slice(&bytes).ok() }
    }
    fn receive(self: &Arc<Self>, text: &str) {
        let Ok(mut envelope) = serde_json::from_str::<Value>(text) else {
            self.wire().error = Some("protocol");
            return;
        };
        let Some(client) = envelope["client_id"].as_str().filter(|id| !id.is_empty()).map(str::to_owned) else { return };
        let stream = envelope["stream_id"].as_str().map(str::to_owned);
        let (named, sequence) = (stream.clone(), envelope["seq_id"].as_i64());
        let key = (client, stream.unwrap_or_else(new_id));
        match envelope["type"].as_str().unwrap_or("") {
            "client_message" => self.deliver(key, sequence, envelope["message"].take()),
            "client_message_chunk" => {
                if let Some(message) = self.assemble(&key, &envelope) {
                    self.deliver(key, sequence, message);
                }
            }
            "ack" => {
                if let (Some(client), Some(sequence)) = (self.wire().clients.get_mut(&key), envelope["seq_id"].as_u64()) {
                    client.acknowledge(sequence, envelope["segment_id"].as_u64());
                }
            }
            "client_closed" => self.close(&key.0, named.as_deref()),
            "ping" => {
                let mut wire = self.wire();
                let known = wire.clients.get_mut(&key).map(|client| client.active = Instant::now()).is_some();
                // "unknown" tells the phone that its connection is gone.
                let pong = json!({
                    "client_id": key.0, "seq_id": sequence.unwrap_or(0), "status": if known { "active" } else { "unknown" },
                    "stream_id": key.1, "type": "pong",
                });
                if let Some(writer) = &wire.writer {
                    let _ = writer.send((pong.to_string(), oneshot::channel().0));
                }
            }
            _ => {}
        }
        if let Some(cursor) = envelope["cursor"].as_str().filter(|cursor| !cursor.is_empty()) {
            self.wire().cursor = Some(cursor.into());
        }
    }

    /// Hold one line until it ends. `Ok` is a line that opened and closed.
    async fn line(self: &Arc<Self>) -> Result<(), Failure> {
        let (installation, current) = self.enrollment().await?;
        let mut headers = vec![
            ("authorization", format!("Bearer {}", current.token)),
            ("user-agent", self.options.user_agent.clone()),
            ("x-codex-installation-id", installation),
            ("x-codex-name", STANDARD.encode(&self.options.name)),
            ("x-codex-protocol-version", PROTOCOL.into()),
            ("x-codex-server-id", current.server),
        ];
        headers.extend(self.wire().cursor.clone().map(|cursor| ("x-codex-subscribe-cursor", cursor)));
        let Socket { mut out, mut frames } =
            match tokio::time::timeout(REQUEST, self.options.net.connect(self.endpoints.socket(), headers)).await {
                Err(_) => return Err(Failure::new("timeout", "Remote Control connection timed out")),
                Ok(Ok(socket)) => socket,
                Ok(Err(Refusal { status: None, message, .. })) => return Err(Failure::new("socket", message)),
                Ok(Err(Refusal { status: Some(status), retry_after, .. })) => {
                    // The relay no longer knows this Mac: sign up afresh.
                    if status == 404 {
                        self.forget(true).await;
                    }
                    let message = format!("Unexpected server response: {status}");
                    return Err(Failure::refused(status, retry_after, "socket", message));
                }
            };
        let (writer, mut queue) = mpsc::unbounded_channel::<(String, oneshot::Sender<()>)>();
        {
            let mut wire = self.wire();
            (wire.status, wire.error) = ("connected", None);
            (wire.connected, wire.connected_at) = (Some(Instant::now()), Some(Utc::now().timestamp_millis()));
            // What the phones may have missed goes first, ahead of anything new.
            for client in wire.clients.values_mut() {
                if client.sent.elapsed() > KEEP_UNREAD {
                    client.unread.clear();
                    client.bytes = 0;
                }
                for item in &client.unread {
                    let _ = writer.send((item.text.clone(), oneshot::channel().0));
                }
            }
            wire.writer = Some(writer);
        }
        log("connected to the Codex relay", Value::Null);
        // A line that goes quiet (sleep, a network change) never ends by
        // itself: it is pinged, and dropped when it stops answering.
        let write = async {
            let mut ping = tokio::time::interval_at(Instant::now() + PING, PING);
            loop {
                tokio::select! {
                    next = queue.recv() => {
                        let Some((text, sent)) = next else { return Ok(()) };
                        out.send(Frame::Text(text)).await?;
                        let _ = sent.send(());
                    }
                    _ = ping.tick() => {
                        self.sweep();
                        out.send(Frame::Ping).await?;
                    }
                }
            }
        };
        let read = async {
            let mut heard = Instant::now();
            loop {
                match tokio::time::timeout_at(heard + SILENCE, frames.next()).await {
                    Err(_) => {
                        self.wire().error = Some("timeout");
                        return Ok(());
                    }
                    Ok(None) => return Ok(()),
                    Ok(Some(frame)) => match frame? {
                        Frame::Text(text) => self.receive(&text),
                        Frame::Pong => heard = Instant::now(),
                        Frame::Ping => {}
                    },
                }
            }
        };
        let ended: Result<(), String> = tokio::select! { ended = write => ended, ended = read => ended };
        ended.map_err(|message| Failure::new("socket", message))
    }
    /// Connections a phone has not used for ten minutes; it pings far more often.
    fn sweep(&self) {
        let mut wire = self.wire();
        let idle: Vec<_> =
            wire.clients.extract_if(|_, client| client.active.elapsed() >= CLIENT_IDLE).map(|(_, client)| client).collect();
        drop(wire);
        close(idle);
    }

    async fn stay_connected(self: &Arc<Self>, stop: &CancellationToken) {
        let (mut delay, mut conflicts, mut since) = (FIRST_RETRY, 0, Instant::now());
        loop {
            {
                let mut wire = self.wire();
                (wire.status, wire.connected, wire.connected_at) = ("connecting", None, None);
            }
            let ended = tokio::select! {
                biased;
                _ = stop.cancelled() => None,
                ended = self.line() => Some(ended),
            };
            // Connections outlive the line and continue on the next one.
            let lasted = {
                let mut wire = self.wire();
                wire.writer = None;
                wire.assemblies.clear();
                wire.connected.is_some_and(|at| at.elapsed() >= STABLE)
            };
            let Some(ended) = ended else { return };
            let mut asked = None;
            if lasted {
                delay = FIRST_RETRY;
            }
            if let Err(error) = ended {
                asked = error.retry;
                conflicts = if error.status == Some(409) { conflicts + 1 } else { 0 };
                if conflicts == 1 {
                    since = Instant::now();
                }
                {
                    // A refusal right after a restart is the relay still holding
                    // the old line, so it shows as waiting.
                    let mut wire = self.wire();
                    (wire.status, wire.error) =
                        if conflicts > 0 { ("waiting", Some("conflict")) } else { ("error", Some(error.code)) };
                }
                warn("connection to the relay failed", json!({ "code": error.code, "status": error.status }));
                if error.code == "not-signed-in" {
                    self.wire().status = "stopped";
                    return;
                }
                if error.code == "unauthorized" || conflicts >= 3 {
                    self.forget(false).await;
                }
                // Refused for far longer than a restart explains: this id is
                // stuck, and a new one means pairing the phones again.
                if conflicts >= 3 && since.elapsed() >= CONFLICT {
                    let renewed = self.identity.lock().await.renew(&self.options.file);
                    if renewed.is_ok() {
                        conflicts = 0;
                        self.reset();
                    }
                }
            }
            self.wire().reconnects += 1;
            // Spread out, so many hosts do not return at once.
            let spread = delay.mul_f64(0.5 + random() / 2.0);
            let pause = asked.map_or(spread, |asked: Duration| spread.max(asked + RETRY_SPREAD.mul_f64(random())));
            tokio::select! {
                biased;
                _ = stop.cancelled() => return,
                _ = tokio::time::sleep(pause) => {}
            }
            delay = (delay * 2).min(LAST_RETRY);
        }
    }
}
fn close(clients: impl IntoIterator<Item = Client>) {
    for client in clients {
        client.closed.cancel();
        client.connection.close();
    }
}
fn random() -> f64 {
    (uuid::Uuid::new_v4().as_u128() as u32) as f64 / u32::MAX as f64
}

#[cfg(test)]
#[path = "relay_tests.rs"]
mod tests;
