//! Worker projection of the *existing* upload service. A profile owns a lease,
//! not another resolver, receipt registry or attachment store. The synchronous
//! channel never drives a stream and never makes a callback into the worker.
use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytes::Bytes;
use dsh_client_file_upload::units::u167a::{
    AgentFacade, ByteStream, CancellationToken, EncodedFileUploadRequest, FileUploadReceiptId,
    FileUploads, HostUploadError, LiveAgentRegistryFacade as UploadLiveAgents, PromptFileBinding,
    RemoteError, SessionId, UploadImageStreamRequest, UploadStreamRequest,
};
use dsh_cordis::js_bridge::{JsBridge, JsHostServiceHandler};
use futures::{future::BoxFuture, stream};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, Weak},
};
use tokio::sync::{mpsc, oneshot};

const CHUNK_BYTES: usize = 64 * 1024;
const MAX_IN_FLIGHT: usize = 16;
const MAX_BINDINGS: usize = 256;
type Reply = Result<Value, String>;
type Key = (String, String); // worker activation identity + its opaque operation id

type Packet = (Bytes, oneshot::Sender<()>);
struct Input {
    send: Option<mpsc::Sender<Packet>>,
    result: BoxFuture<'static, Reply>,
}
struct Flight {
    session: SessionId,
    signal: CancellationToken,
    input: Option<tokio::sync::Mutex<Input>>,
}
// Delivery is a separate operation from durable storage: the worker can
// lose an async reply to cancellation, activation teardown, or process exit.
// Only a receipt produced by this exact native call can enter this guard.
struct Delivery {
    session: SessionId,
    uploads: Arc<FileUploads>,
    receipt: Option<FileUploadReceiptId>,
}
impl Delivery {
    fn accept(mut self) -> Reply {
        let receipt = self.receipt.as_ref().ok_or_else(cancelled)?;
        if !self.uploads.can_deliver_receipt(&self.session, receipt) {
            return Err(cancelled());
        }
        self.receipt = None;
        Ok(Value::Null)
    }
}
impl Drop for Delivery {
    fn drop(&mut self) {
        if let Some(receipt) = self.receipt.take() {
            self.uploads.revoke_receipt(&receipt);
        }
    }
}
#[derive(Default)]
struct Run {
    epoch: u64,
    deliveries: HashMap<Key, Delivery>,
    closed: bool,
    flights: HashMap<Key, Arc<Flight>>,
    starts: HashSet<Key>,
    bindings: HashMap<Key, PromptFileBinding>,
}
impl Run {
    fn start(&mut self, id: Key) -> Result<(), String> {
        if self.starts.len() + self.flights.len() + self.deliveries.len() >= MAX_IN_FLIGHT
            || self.flights.contains_key(&id)
            || self.deliveries.contains_key(&id)
            || !self.starts.insert(id)
        {
            return Err(invalid());
        }
        Ok(())
    }
    fn reserve(&mut self, id: &Key, flight: Arc<Flight>, epoch: u64) -> Result<(), String> {
        if epoch != self.epoch || !self.starts.remove(id) {
            return Err(cancelled());
        }
        self.flights.insert(id.clone(), flight);
        Ok(())
    }
}
struct Shared {
    uploads: Arc<FileUploads>,
    agents: UploadLiveAgents,
    run: Mutex<Run>,
}

pub(crate) struct Lease(Arc<Shared>);
impl Lease {
    pub(crate) fn close(&self) {
        self.0.reset(true);
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.close();
    }
}
struct Handler {
    generation: String,
    shared: Weak<Shared>,
}

pub(crate) fn handler(
    generation: String,
    uploads: Arc<FileUploads>,
    agents: UploadLiveAgents,
) -> (Arc<Lease>, Arc<dyn JsHostServiceHandler>) {
    let shared = Arc::new(Shared {
        uploads,
        agents,
        run: Mutex::new(Run::default()),
    });
    let handler = Arc::new(Handler {
        generation,
        shared: Arc::downgrade(&shared),
    });
    (Arc::new(Lease(shared)), handler)
}

pub(crate) fn install(
    bridge: Arc<dyn JsBridge>,
    generation: String,
    uploads: Arc<FileUploads>,
    agents: UploadLiveAgents,
) -> Arc<Lease> {
    let (lease, handler) = handler(generation, uploads, agents);
    bridge.add_host_service_handler(handler);
    lease
}

fn coded(error: RemoteError) -> String {
    json!({"code":error.code,"message":error.message,"data":error.details}).to_string()
}
fn failed(error: HostUploadError) -> String {
    match error {
        HostUploadError::Remote(error) => coded(error),
        HostUploadError::Exception(message) => message,
    }
}
fn cancelled() -> String {
    coded(RemoteError::cancelled())
}
fn invalid() -> String {
    "invalid file upload operation".into()
}
fn text<'a>(params: &'a Value, name: &str) -> Result<&'a str, String> {
    params
        .get(name)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 1024)
        .ok_or_else(invalid)
}
fn key(params: &Value, name: &str) -> Result<Key, String> {
    Ok((
        text(params, "ownerId")?.to_owned(),
        text(params, name)?.to_owned(),
    ))
}
fn value(input: impl Serialize) -> Reply {
    serde_json::to_value(input).map_err(|_| invalid())
}

impl Shared {
    fn lock(&self) -> Result<MutexGuard<'_, Run>, String> {
        let guard = self.run.lock().map_err(|_| invalid())?;
        if guard.closed {
            return Err(cancelled());
        }
        Ok(guard)
    }
    fn reset(&self, close: bool) {
        let old = {
            let mut state = self.run.lock().unwrap_or_else(|e| e.into_inner());
            if state.closed {
                return;
            }
            for flight in state.flights.values() {
                flight.signal.cancel();
            }
            let old = std::mem::take(&mut *state);
            state.epoch = old.epoch.wrapping_add(1);
            state.closed = close;
            old
        };
        // Dropping the pending bindings rolls back uncommitted ownership.
        // Drop futures (and any staged temporary) outside the registry lock.
        drop(old);
    }
    fn agent(&self, p: &Value) -> Result<Arc<dyn AgentFacade>, String> {
        let id = text(p, "agentId")?;
        let scope = text(p, "scopeKey")?;
        let agent = self
            .agents
            .live_registry()
            .get(&dsh_core::ids::SessionId::from(id))
            .filter(|a| !a.is_disposed() && a.scope_key().id().to_string() == scope)
            .ok_or_else(|| {
                coded(RemoteError::new(
                    "session/not-found",
                    format!("session \"{id}\" is not attached"),
                    dsh_client_file_upload::units::u167a::error::detail_object(
                        json!({"sessionId":id}),
                    ),
                ))
            })?;
        // Use the owner's canonical facade cache: staging checks Arc identity.
        Ok(self.agents.facade_for(agent))
    }
    fn sync(&self, op: &str, p: &Value) -> Reply {
        let owner = text(p, "ownerId")?;
        if op == "start" {
            // A synchronous reservation precedes dispatch of the first async
            // frame. Abort can now simply remove it: a delayed frame can never
            // resurrect a cancelled operation, even after many later aborts.
            self.lock()?.start(key(p, "uploadId")?)?;
            return Ok(Value::Null);
        }
        if op == "accept" {
            let delivery = self
                .lock()?
                .deliveries
                .remove(&key(p, "uploadId")?)
                .ok_or_else(cancelled)?;
            return delivery.accept();
        }
        if op == "settle" {
            let commit = p["commit"].as_bool().ok_or_else(invalid)?;
            let binding = self
                .lock()?
                .bindings
                .remove(&key(p, "bindingId")?)
                .ok_or_else(invalid)?;
            if commit {
                binding.commit();
            }
            return Ok(Value::Null);
        }
        let agent = self.agent(p)?;
        let mut run = self.lock()?;
        match op {
            "resolve" => value(
                self.uploads
                    .resolve(&agent, &FileUploadReceiptId::new(text(p, "receiptId")?)),
            ),
            "bindPrompt" => {
                let rows = p["receiptIds"].as_array().ok_or_else(invalid)?;
                if rows.len() > 4096 || run.bindings.len() >= MAX_BINDINGS {
                    return Err(invalid());
                }
                let ids = rows
                    .iter()
                    .map(|row| {
                        row.as_str()
                            .filter(|id| id.len() <= 1024)
                            .map(FileUploadReceiptId::new)
                            .ok_or_else(invalid)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let binding = self
                    .uploads
                    .bind_prompt(&agent, &ids, text(p, "requestId")?)
                    .map_err(coded)?;
                let id = uuid::Uuid::new_v4().to_string();
                run.bindings.insert((owner.into(), id.clone()), binding);
                Ok(json!({"bindingId":id}))
            }
            "retirePrompt" => {
                self.uploads.retire_prompt(&agent, text(p, "requestId")?);
                Ok(Value::Null)
            }
            _ => Err(invalid()),
        }
    }
    fn abort(&self, id: Key) -> Reply {
        let removed = {
            let mut run = self.lock()?;
            run.starts.remove(&id);
            if let Some(flight) = run.flights.get(&id) {
                flight.signal.cancel();
            }
            (run.flights.remove(&id), run.deliveries.remove(&id))
        };
        drop(removed);
        Ok(Value::Null)
    }
    fn complete(
        &self,
        id: &Key,
        flight: &Arc<Flight>,
        result: Reply,
        allow_delivery: bool,
    ) -> Reply {
        // Install rollback before either the lease or the flight is checked:
        // even a save winning the cancellation race must not leak a receipt.
        let delivery = result
            .as_ref()
            .ok()
            .and_then(|value| value["receiptId"].as_str())
            .map(|id| Delivery {
                session: flight.session.clone(),
                uploads: self.uploads.clone(),
                receipt: Some(FileUploadReceiptId::new(id)),
            });
        let mut run = self.lock()?;
        if !run.flights.get(id).is_some_and(|f| Arc::ptr_eq(f, flight)) {
            return Err(cancelled());
        }
        run.flights.remove(id);
        if result.is_ok() {
            if !allow_delivery {
                return Err(invalid());
            }
            run.deliveries
                .insert(id.clone(), delivery.ok_or_else(invalid)?);
        }
        result
    }
    async fn begin(&self, id: &Key, p: &Value, epoch: u64) -> Reply {
        let session_id = SessionId::new(text(p, "sessionId")?);
        let media_type = match text(p, "kind")? {
            "image" => Some(text(p, "mediaType")?.to_owned()),
            "file" => None,
            _ => return Err(invalid()),
        };
        let name = match p.get("name") {
            None => None,
            Some(value) => Some(value.as_str().ok_or_else(invalid)?.to_owned()),
        };
        let (send, recv) = mpsc::channel::<Packet>(1);
        let (ready, accepted) = oneshot::channel();
        let data: ByteStream = Box::pin(stream::unfold(
            (recv, Some(ready)),
            |(mut rx, ready)| async move {
                if let Some(ready) = ready {
                    let _ = ready.send(());
                }
                let (bytes, ack) = rx.recv().await?;
                let _ = ack.send(());
                Some((Ok(bytes), (rx, None)))
            },
        ));
        let token = CancellationToken::new();
        let signal = Some(token.clone());
        let uploads = self.uploads.clone();
        let session = session_id.clone();
        let result = Box::pin(async move {
            match media_type {
                Some(media_type) => value(
                    uploads
                        .upload_image_stream(UploadImageStreamRequest {
                            session_id,
                            data,
                            media_type,
                            name,
                            signal,
                        })
                        .await
                        .map_err(failed)?,
                ),
                None => value(
                    uploads
                        .upload_stream(UploadStreamRequest {
                            session_id,
                            data,
                            name,
                            signal,
                        })
                        .await
                        .map_err(failed)?,
                ),
            }
        });
        let flight = Arc::new(Flight {
            session,
            signal: token,
            input: Some(tokio::sync::Mutex::new(Input {
                send: Some(send),
                result,
            })),
        });
        let mut input = flight.input.as_ref().expect("stream input").lock().await;
        self.lock()?.reserve(id, flight.clone(), epoch)?;
        // Resolve a cold target and check deployment limits before pulling
        // any worker bytes. The retained future pins the exact Agent identity
        // even if the same session ID is disposed and reopened mid-stream.
        tokio::select! {
            biased;
            _=flight.signal.cancelled()=>Err(cancelled()),
            result=&mut input.result=>self.complete(id,&flight,result,false),
            ready=accepted=>{
                if ready.is_err(){return self.complete(id,&flight,Err(invalid()),false);}
                Ok(Value::Null)
            }
        }
    }
    async fn upload(&self, id: &Key, p: &Value, epoch: u64) -> Reply {
        let agent = self.agent(p)?;
        if p["request"]
            .get("name")
            .is_some_and(|name| !name.is_string())
        {
            return Err(invalid());
        }
        let request = serde_json::from_value::<EncodedFileUploadRequest>(p["request"].clone())
            .map_err(|_| invalid())?;
        let flight = Arc::new(Flight {
            session: agent.session_id(),
            signal: CancellationToken::new(),
            input: None,
        });
        self.lock()?.reserve(id, flight.clone(), epoch)?;
        let result = tokio::select! {
            biased;
            _=flight.signal.cancelled()=>Err(cancelled()),
            stored=self.uploads.upload(agent,request,Some(flight.signal.clone()))=>stored.map_err(failed).and_then(value),
        };
        self.complete(id, &flight, result, true)
    }
    async fn pump(&self, id: &Key, p: &Value, finish: bool) -> Reply {
        let flight = self.lock()?.flights.get(id).cloned().ok_or_else(invalid)?;
        // Exactly one outstanding chunk per stream, even if a worker sends
        // concurrent frames. Abort bypasses this lock and can interrupt EOF.
        let mut input = flight
            .input
            .as_ref()
            .ok_or_else(invalid)?
            .try_lock()
            .map_err(|_| invalid())?;
        let input = &mut *input;
        if finish {
            input.send.take();
            let result = tokio::select! {
                biased;
                _=flight.signal.cancelled()=>Err(cancelled()),
                result=&mut input.result=>result,
            };
            return self.complete(id, &flight, result, true);
        }
        let data = match decode_chunk(p) {
            Ok(data) => data,
            Err(error) => return self.complete(id, &flight, Err(error), false),
        };
        let (ack, received) = oneshot::channel();
        if input
            .send
            .as_ref()
            .ok_or_else(invalid)?
            .try_send((data, ack))
            .is_err()
        {
            return self.complete(id, &flight, Err(invalid()), false);
        }
        // Poll only while a caller is awaiting a chunk or the final result.
        // There is no detached producer/task or aggregate of the file. Each
        // ack requires an actual pull by the native attachment service.
        tokio::select! {
            biased;
            _=flight.signal.cancelled()=>Err(cancelled()),
            result=&mut input.result=>self.complete(id,&flight,result,false),
            pulled=received=>{
                if pulled.is_err(){return self.complete(id,&flight,Err(invalid()),false);}
                Ok(Value::Null)
            }
        }
    }
}

fn decode_chunk(p: &Value) -> Result<Bytes, String> {
    let data = p["data"]
        .as_str()
        .filter(|data| data.len() <= CHUNK_BYTES.div_ceil(3) * 4)
        .ok_or_else(invalid)?;
    let bytes = STANDARD.decode(data).map_err(|_| invalid())?;
    if bytes.len() > CHUNK_BYTES {
        return Err(invalid());
    }
    Ok(bytes.into())
}

impl Handler {
    fn current(&self, p: &Value) -> Option<Arc<Shared>> {
        // Handlers are chained and survive a profile reload. An old handler
        // must yield to the matching generation instead of claiming its call.
        if p["generation"].as_str() != Some(self.generation.as_str()) {
            return None;
        }
        self.shared.upgrade()
    }
    fn clear_run(&self) {
        if let Some(shared) = self.shared.upgrade() {
            shared.reset(false);
        }
    }
}

#[async_trait]
impl JsHostServiceHandler for Handler {
    async fn call(&self, service: &str, p: Value) -> Result<Option<Value>, String> {
        let Some(op) = service.strip_prefix("fileUploads/") else {
            return Ok(None);
        };
        let Some(shared) = self.current(&p) else {
            return Ok(None);
        };
        if !matches!(op, "begin" | "chunk" | "finish" | "abort" | "upload") {
            return Ok(None);
        }
        let epoch = shared.lock()?.epoch;
        let id = key(&p, "uploadId")?;
        match op {
            "begin" => shared.begin(&id, &p, epoch).await,
            "chunk" => shared.pump(&id, &p, false).await,
            "finish" => shared.pump(&id, &p, true).await,
            "abort" => shared.abort(id),
            "upload" => shared.upload(&id, &p, epoch).await,
            _ => return Ok(None),
        }
        .map(Some)
    }
    fn call_sync(&self, service: &str, p: &Value) -> Option<Reply> {
        let op = service.strip_prefix("fileUploads/")?;
        if !matches!(
            op,
            "resolve" | "bindPrompt" | "settle" | "retirePrompt" | "accept" | "start"
        ) {
            return None;
        }
        Some(self.current(p)?.sync(op, p))
    }
    fn worker_exited(&self) {
        self.clear_run();
    }
    fn worker_suspended(&self) {
        self.clear_run();
    }
    fn idle_pin(&self) -> Option<String> {
        let shared = self.shared.upgrade()?;
        let run = shared.lock().ok()?;
        (!run.starts.is_empty()
            || !run.flights.is_empty()
            || !run.bindings.is_empty()
            || !run.deliveries.is_empty())
        .then(|| "in-progress file upload or prompt binding".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_or_retired_starts_cannot_admit_late_saves() {
        let mut run = Run::default();
        let id = ("owner".into(), "upload".into());
        let flight = Arc::new(Flight {
            session: SessionId::new("test"),
            signal: CancellationToken::new(),
            input: None,
        });
        run.start(id.clone()).unwrap();
        assert!(run.start(id.clone()).is_err());
        run.starts.remove(&id);
        for i in 0..512 {
            let other = ("owner".into(), i.to_string());
            run.start(other.clone()).unwrap();
            run.starts.remove(&other);
        }
        assert!(run.reserve(&id, flight.clone(), 0).is_err());
        run.epoch = 1;
        run.start(id.clone()).unwrap();
        assert!(run.reserve(&id, flight.clone(), 0).is_err());
        run.reserve(&id, flight, 1).unwrap();
        for i in 1..MAX_IN_FLIGHT {
            run.start(("second".into(), i.to_string())).unwrap();
        }
        assert!(run.start(("third".into(), "overflow".into())).is_err());
    }

    #[test]
    fn both_sides_of_the_base64_boundary_are_bounded() {
        let input = vec![0x7f; CHUNK_BYTES];
        assert_eq!(
            decode_chunk(&json!({"data":STANDARD.encode(&input)}))
                .unwrap()
                .as_ref(),
            input.as_slice()
        );
        // One extra byte still fits in the same number of base64 characters.
        assert!(decode_chunk(&json!({"data":STANDARD.encode(vec![0;CHUNK_BYTES+1])})).is_err());
        assert!(decode_chunk(&json!({"data":STANDARD.encode(vec![0;CHUNK_BYTES+3])})).is_err());
        assert!(decode_chunk(&json!({"data":"am8!"})).is_err());
    }
}
