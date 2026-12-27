//! One receipt registry shared by the dispatcher, a real isolated worker and
//! native prompt admission. Only the attachment bytes are kept in a test double.
use super::super::upload_bridge;
use super::{dispose, observe, register_on};
use async_trait::async_trait;
use dsh_api_gateway::units::u001::{
    gateway::TypertGatewayDispatcher,
    types::{Interactions, InvokeRemoteRequest, PeerScope, Principal, PrincipalKind},
};
use dsh_client_file_upload::units::u167a::{
    AgentFacade, AttachmentFacade, AttachmentId, CancellationToken, EncodedFileUploadRequest,
    FileAttachmentRef, FileUploadReceiptId, FileUploads, ImageAttachmentLimits, ImageAttachmentRef,
    ImageMediaType, LiveAgentRegistryFacade, SaveImageAttachment, StagedAttachment,
    error::StoreFailure, host::SaveFileStreamAttachment, resolve_command_file_receipt,
};
use dsh_client_file_upload::units::u167a::{
    AgentRegistryFacade, LiveAgentResolver, MaterializedSessionMap,
};
use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec, NodeJsBridge};
use dsh_core::{
    events::{EventEnvelope, SESSION_FORMAT_VERSION},
    session_header::{SessionHeader, SessionOrigin},
};
use dsh_core_session::units::u023a::LiveSession;
use futures::StreamExt;
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::Notify;

#[derive(Default)]
struct Memory {
    encoded: Mutex<Vec<String>>,
    files: Mutex<Vec<Vec<u8>>>,
    images: Mutex<Vec<Vec<u8>>>,
    saving: Notify,
    resume: Notify,
}

fn file(name: Option<String>, bytes: u64) -> FileAttachmentRef {
    FileAttachmentRef {
        attachment_id: AttachmentId::new("sha256:fixture"),
        name: name.unwrap_or_else(|| "fixture.bin".into()),
        bytes,
    }
}

#[async_trait]
impl AttachmentFacade for Memory {
    fn image_limits(&self) -> ImageAttachmentLimits {
        ImageAttachmentLimits {
            max_image_bytes: 8,
            max_images_per_message: 2,
            max_message_image_bytes: 4,
            max_image_pixels: 64,
            max_image_dimension: 8,
            media_types: vec![ImageMediaType::Png],
        }
    }
    async fn admit_encoded_file(
        &self,
        data: String,
        name: Option<String>,
    ) -> Result<FileAttachmentRef, StoreFailure> {
        self.encoded.lock().unwrap().push(data);
        if name.as_deref() == Some("paused") {
            self.saving.notify_one();
            self.resume.notified().await;
        }
        Ok(file(name, 3))
    }
    async fn save_file_stream(
        &self,
        mut request: SaveFileStreamAttachment,
    ) -> Result<FileAttachmentRef, StoreFailure> {
        let mut bytes = Vec::new();
        while let Some(chunk) = request.data.next().await {
            bytes.extend_from_slice(&chunk.map_err(StoreFailure::internal)?);
        }
        let result = file(request.name, bytes.len() as u64);
        self.files.lock().unwrap().push(bytes);
        Ok(result)
    }
    async fn save_images(
        &self,
        inputs: Vec<SaveImageAttachment>,
    ) -> Result<Vec<ImageAttachmentRef>, StoreFailure> {
        Ok(inputs
            .into_iter()
            .map(|input| {
                self.images.lock().unwrap().push(input.data.to_vec());
                ImageAttachmentRef {
                    attachment_id: AttachmentId::new("sha256:picture"),
                    media_type: input.media_type,
                    bytes: input.data.len() as u64,
                    width: 1,
                    height: 1,
                    name: input.name,
                    original_dimensions: None,
                }
            })
            .collect())
    }
}

struct Fixture {
    agents: LiveAgentRegistryFacade,
    store: Arc<Memory>,
    uploads: Arc<FileUploads>,
    gateway: TypertGatewayDispatcher,
    active: Arc<AtomicBool>,
}
impl Fixture {
    fn new() -> Self {
        let agents = LiveAgentRegistryFacade::default();
        let store = Arc::new(Memory::default());
        let uploads = Arc::new(FileUploads::new(store.clone(), Arc::new(agents.clone())));
        assert!(uploads.begin_generation(1));
        let active = Arc::new(AtomicBool::new(true));
        let mut gateway = TypertGatewayDispatcher::new();
        register_on(
            &mut gateway,
            uploads.clone(),
            agents.clone(),
            active.clone(),
        );
        Self {
            agents,
            store,
            uploads,
            gateway,
            active,
        }
    }
    fn session(id: &str) -> LiveSession {
        let header = SessionHeader {
            id: id.into(),
            version: SESSION_FORMAT_VERSION,
            created_at: 1,
            is_seeded: false,
            cwd: Some("/fixture".into()),
            parent_session: None,
            delegation_depth: None,
            agent_preset: None,
            origin: (id == "child").then_some(SessionOrigin::Subagent),
        };
        LiveSession::new(header, vec![]).unwrap()
    }
    fn activate(&self, id: &str) -> (Arc<dyn AgentFacade>, u64, Value) {
        let session = Self::session(id);
        let object_id = session.object_id();
        let facade = self.agents.activate(session, Default::default()).unwrap();
        let facts = json!({"id":id,"scopeKey":facade.agent().scope_key().id().to_string(),"isSubagent":facade.is_subagent()});
        (facade, object_id, facts)
    }
    async fn upload(&self, agent: &Arc<dyn AgentFacade>, name: &str) -> FileUploadReceiptId {
        self.uploads
            .upload(agent.clone(), encoded(name), None)
            .await
            .unwrap()
            .receipt_id
    }
}
fn encoded(name: &str) -> EncodedFileUploadRequest {
    EncodedFileUploadRequest {
        data: "AQID".into(),
        name: Some(name.into()),
    }
}
fn request(agent: &str) -> InvokeRemoteRequest {
    InvokeRemoteRequest {
        namespace: "fileUploads".into(),
        method: "upload".into(),
        args: json!({"agentId":agent,"request":encoded("dispatch.bin")})
            .as_object()
            .unwrap()
            .clone(),
        uplink_window: None,
        peer: PeerScope::owner(),
        signal: None,
    }
}
fn message(rpc: Value) -> EventEnvelope {
    serde_json::from_value(json!({"type":"user/message", "seq":0,"time":1,
        "data":{"source":{"kind":"user","rpcId":rpc},"content":[]}}))
    .unwrap()
}

#[tokio::test]
async fn dispatcher_and_history_share_only_the_exact_live_session() {
    let f = Fixture::new();
    let (a, old_id, _) = f.activate("a");
    let (b, other_id, _) = f.activate("b");
    f.activate("child");
    let mut guest = request("a");
    guest.peer = PeerScope::with_id(
        "viewer",
        Principal {
            kind: PrincipalKind::Guest,
            id: None,
        },
        Interactions::None,
        PeerScope::owner().signal,
    );
    assert_eq!(
        f.gateway.invoke(guest).await.unwrap_err().code,
        "remote-access/denied"
    );
    for (id, code) in [
        ("missing", "session/not-found"),
        ("child", "subagent/attachment-invalid"),
    ] {
        assert_eq!(f.gateway.invoke(request(id)).await.unwrap_err().code, code);
    }
    let mut malformed = request("a");
    malformed.args["request"]["name"] = Value::Null;
    assert!(f.gateway.invoke(malformed).await.is_err());
    let mut extra = request("a");
    extra.args.insert("unexpected".into(), json!(true));
    assert!(f.gateway.invoke(extra).await.is_err());
    assert!(f.store.encoded.lock().unwrap().is_empty());
    let receipt = f.gateway.invoke(request("a")).await.unwrap();
    let id = FileUploadReceiptId::new(receipt["receiptId"].as_str().unwrap());
    assert_eq!(receipt["file"]["name"], "dispatch.bin");
    assert!(f.uploads.resolve(&b, &id).is_none());
    f.uploads
        .bind_prompt(&a, std::slice::from_ref(&id), "accepted")
        .unwrap()
        .commit();
    observe(&f.uploads, other_id, &message(json!("accepted")));
    observe(&f.uploads, old_id, &message(json!(11)));
    assert!(f.uploads.resolve(&a, &id).is_some());
    observe(&f.uploads, old_id, &message(json!("accepted")));
    assert!(f.uploads.resolve(&a, &id).is_none());
    let old = f.upload(&a, "old").await;
    f.agents.live_registry().dispose(&"a".into());
    let (replacement, new_id, _) = f.activate("a");
    assert_ne!(old_id, new_id);
    assert!(f.uploads.resolve(&replacement, &old).is_none());
    let fresh = f.upload(&replacement, "new").await;
    dispose(&f.uploads, old_id);
    assert!(f.uploads.resolve(&a, &old).is_none());
    assert!(f.uploads.resolve(&replacement, &fresh).is_some());
    f.active.store(false, Ordering::SeqCst);
    assert_eq!(
        f.gateway.invoke(request("a")).await.unwrap_err().code,
        "gateway/service-unavailable"
    );
}

#[tokio::test]
async fn cancellation_during_save_cannot_mint_a_receipt() {
    let f = Fixture::new();
    let (a, _, _) = f.activate("a");
    let signal = CancellationToken::new();
    let saving = f
        .uploads
        .upload(a.clone(), encoded("paused"), Some(signal.clone()));
    tokio::pin!(saving);
    tokio::select! {
        result=&mut saving => panic!("save bypassed gate: {result:?}"),
        _=f.store.saving.notified()=>(),
    }
    signal.cancel();
    f.store.resume.notify_one();
    let err = saving.await.unwrap_err();
    assert_eq!(err.remote_error().unwrap().code, "gateway/cancelled");
}

#[tokio::test]
async fn overlapping_claims_cannot_rollback_another_request() {
    let f = Fixture::new();
    let (a, _, _) = f.activate("a");
    let first = f.upload(&a, "first").await;
    let second = f.upload(&a, "second").await;
    let claim = || {
        f.uploads
            .bind_prompt(&a, std::slice::from_ref(&first), "pending")
            .unwrap()
    };
    let pending = claim();
    assert!(
        f.uploads
            .bind_prompt(&a, &[second.clone(), first.clone()], "conflict")
            .is_err()
    );
    f.uploads
        .bind_prompt(&a, std::slice::from_ref(&second), "accepted")
        .unwrap()
        .commit();
    drop(pending);
    claim().commit();
    f.uploads
        .bind_prompt(&a, std::slice::from_ref(&first), "next")
        .unwrap()
        .commit();
    f.uploads.retire_prompt(&a, "pending");
    assert!(f.uploads.resolve(&a, &first).is_some());
    f.uploads.retire_prompt(&a, "next");
    f.uploads.retire_prompt(&a, "accepted");
    assert!(f.uploads.resolve(&a, &first).is_none());
    assert!(f.uploads.resolve(&a, &second).is_none());
}

#[tokio::test]
async fn late_save_and_stale_close_cannot_cross_generation() {
    let f = Fixture::new();
    let (a, _, _) = f.activate("a");
    let old = f.upload(&a, "original").await;
    let saving = f.uploads.upload(a.clone(), encoded("paused"), None);
    tokio::pin!(saving);
    tokio::select! {
        result = &mut saving => panic!("save bypassed gate: {result:?}"),
        _ = f.store.saving.notified() => (),
    }
    assert!(f.uploads.close_generation(1));
    assert!(f.uploads.resolve(&a, &old).is_none());
    assert!(f.uploads.begin_generation(2));
    let fresh = f.upload(&a, "fresh").await;
    assert!(!f.uploads.close_generation(1));
    f.store.resume.notify_one();
    let err = saving.await.unwrap_err();
    assert_eq!(
        err.remote_error().unwrap().code,
        "gateway/service-unavailable"
    );
    assert!(f.uploads.resolve(&a, &fresh).is_some());
}

// Limit isolation to this test: the bridge consults the process home for its
// script cache before it sees the EvalScope. A successful zero-test child is
// not sufficient: the last native assertions must also have run.
#[cfg(unix)]
#[tokio::test]
async fn isolated_worker_shares_dispatcher_receipts_and_unwinds() {
    const CHILD: &str = "DSH_UPLOAD_PROBE";
    let name = format!(
        "{}::isolated_worker_shares_dispatcher_receipts_and_unwinds",
        module_path!().split_once("::").unwrap().1
    );
    if std::env::var(CHILD).as_deref() == Ok(name.as_str()) {
        let root = std::env::current_dir().unwrap();
        assert_eq!(
            std::fs::canonicalize(std::env::var_os("DSH_HOME").unwrap()).unwrap(),
            root
        );
        tokio::time::timeout(Duration::from_secs(35), worker(&root))
            .await
            .expect("worker probe stalled");
        std::fs::write(root.join("completed"), name).unwrap();
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let mut child = tokio::process::Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", &name])
        .current_dir(temp.path())
        .env_clear()
        .env(CHILD, &name)
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", temp.path())
        .env("DSH_HOME", temp.path())
        .env("TMPDIR", temp.path())
        .env("NODE_COMPILE_CACHE", temp.path().join("cache"))
        .kill_on_drop(true);
    let status = tokio::time::timeout(Duration::from_secs(50), child.status())
        .await
        .unwrap()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        std::fs::read_to_string(temp.path().join("completed")).unwrap(),
        name
    );
}

// The checkout's admission helper is the original session-controller consumer.
// No loading the application, its plugins, or any external JS dependencies.
#[cfg(unix)]
fn admission() -> &'static str {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/api/session-controller/src/commands.ts"
    ));
    let start = source.find("function resolvePromptFileReceipts(").unwrap();
    let body = &source[start..];
    &body[..body.find("\n}").unwrap() + 2]
}

#[cfg(unix)]
async fn worker(root: &Path) {
    let f = Fixture::new();
    let (a, owner_id, facts) = f.activate("a");
    let (_, _, other) = f.activate("b");
    let sessions = Arc::new(MaterializedSessionMap::new());
    sessions.insert(Fixture::session("cold"));
    let _resolver = f
        .uploads
        .register_agent_resolver(Arc::new(LiveAgentResolver::new(
            f.agents.clone(),
            sessions,
            Default::default(),
        )))
        .unwrap();
    let native = f.gateway.invoke(request("a")).await.unwrap();
    let native_id = FileUploadReceiptId::new(native["receiptId"].as_str().unwrap());
    let bridge = Arc::new(NodeJsBridge::default());
    let lease = upload_bridge::install(
        bridge.clone(),
        "1".into(),
        f.uploads.clone(),
        f.agents.clone(),
    );
    let mut scope = EvalScope::new()
        .with_cwd(root)
        .with_dsh_home(root)
        .with_service(
            "fileUploads",
            json!({"generation":"1","agentResolverRegistered":true}),
        );
    scope.service_names.push("agents".into());
    let activate = |name: &str, source: &str| {
        let path = root.join(name);
        std::fs::write(&path, source).unwrap();
        let spec = JsPluginSpec::new(name, path.to_string_lossy())
            .with_config(json!({"native":native_id}));
        let scope = scope.clone();
        let bridge = bridge.clone();
        async move {
            bridge
                .activate_plugin(&spec, &scope)
                .await
                .unwrap()
                .activation_id
        }
    };
    let initial = activate(
        "ready.mjs",
        "export function apply(ctx) { if (!ctx.fileUploads) throw new Error('no uploads'); }",
    )
    .await;
    bridge
        .push_event("agents/snapshot", json!([facts, other]))
        .await;
    let consumer = activate("prompt.mts", &format!("{}\n{}", admission(), CONSUMER)).await;
    let report = bridge
        .eval_expression("globalThis.uploadReport.receipts", &scope)
        .await
        .unwrap()
        .into_json();
    let receipt = |name: &str| FileUploadReceiptId::new(report[name].as_str().unwrap());
    let id = receipt("encoded");
    let stream = receipt("stream");
    let picture = receipt("image");
    let cold = f.agents.get(&"cold".into()).unwrap();
    assert_eq!(
        resolve_command_file_receipt(&f.uploads, &cold, &receipt("cold"))
            .unwrap()
            .bytes,
        1
    );
    assert_eq!(f.store.encoded.lock().unwrap().as_slice(), ["AQID", "BAUG"]);
    let mut expected = vec![7u8; 65537];
    expected.extend([8, 9]);
    assert_eq!(*f.store.files.lock().unwrap(), [expected, vec![10u8]]);
    assert_eq!(*f.store.images.lock().unwrap(), [vec![1u8, 2, 3]]);
    assert_eq!(
        resolve_command_file_receipt(&f.uploads, &a, &stream)
            .unwrap()
            .bytes,
        65539
    );
    assert!(resolve_command_file_receipt(&f.uploads, &a, &picture).is_none());
    assert!(matches!(
        f.uploads.resolve(&a, &picture),
        Some(StagedAttachment::Image {
            encoded_bytes: 3,
            ..
        })
    ));
    // A rejected mixed binding and an explicit rollback must not move the
    // original native receipt away from the committed prompt.
    observe(&f.uploads, owner_id, &message(json!("accepted")));
    assert!(f.uploads.resolve(&a, &native_id).is_none());
    assert!(f.uploads.resolve(&a, &picture).is_none());
    assert!(f.uploads.resolve(&a, &id).is_some());
    // Drop an activation while a producer's next() is still unresolved and
    // an uncommitted binding shadows the previous owner.
    assert!(
        bridge
            .dispose_plugin(&consumer)
            .await
            .unwrap()
            .errors
            .is_empty()
    );
    f.uploads.retire_prompt(&a, "prior");
    assert!(f.uploads.resolve(&a, &id).is_none());
    let check = activate(
        "after.mjs",
        r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const p = globalThis.uploadReport;
  assert.equal(await p.cancelled, 'AbortError');
  assert.equal(await p.returned, true);
  const uploads = ctx.fileUploads, a = ctx.agents.get('a');
  assert.equal(uploads.resolve(a, p.encoded), undefined);
  const binding = uploads.bindPrompt(a, [p.stream], 'queued');
  binding.commit(); binding[Symbol.dispose]();
  uploads.retirePrompt(a, 'queued');
  assert.equal(uploads.resolve(a,p.stream), undefined);
  p.checked = true;
}
"#,
    )
    .await;
    assert!(f.uploads.resolve(&a, &stream).is_none());
    // The JS mirror still regards its old Agent as current. The native scope
    // comparison must reject it before the worker receives a new snapshot.
    f.agents.live_registry().dispose(&"a".into());
    let (_, _, fresh) = f.activate("a");
    let stale = activate(
        "stale.mjs",
        r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const old = globalThis.oldAgent = ctx.agents.get('a');
  await assert.rejects(ctx.fileUploads.upload(old,{data:'BAUG'}),{code:'session/not-found'});
  uploadReport.stale = true;
}
"#,
    )
    .await;
    bridge.push_event("agents/snapshot", json!([fresh])).await;
    let last = activate(
        "fresh.mjs",
        r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.notEqual(ctx.agents.get('a'), oldAgent);
  assert.equal(ctx.fileUploads.resolve(oldAgent,uploadReport.stream), undefined);
  assert.equal(uploadReport.stale && uploadReport.checked, true);
  globalThis.uploadCompleted = true;
}
"#,
    )
    .await;
    assert_eq!(
        bridge
            .eval_expression("globalThis.uploadCompleted", &scope)
            .await
            .unwrap()
            .into_json(),
        json!(true)
    );
    assert_eq!(f.store.encoded.lock().unwrap().len(), 2);
    assert_eq!(f.store.files.lock().unwrap().len(), 2);
    for id in [last, stale, check, initial] {
        assert!(bridge.dispose_plugin(&id).await.unwrap().errors.is_empty());
    }
    lease.close();
    bridge.shutdown().await.unwrap();
}

#[cfg(unix)]
const CONSUMER: &str = r#"
import assert from 'node:assert/strict';
class RemoteError extends Error {
  constructor(code,message,details) { super(message); this.code=code; this.details=details; }
}
export const inject = ['agents','fileUploads'];
export async function apply(ctx, {native}) {
  const uploads = ctx.fileUploads, a = ctx.agents.get('a'), b = ctx.agents.get('b');
  assert.ok(a && b);
  assert.throws(() => uploads.registerAgentResolver(async () => a), /already registered/);
  assert.equal(uploads.resolve(b,native),undefined);
  assert.equal(uploads.resolve({...a},native),undefined);
  assert.equal(uploads.resolve(a,native).attachment.name,'dispatch.bin');
  await assert.rejects(uploads.upload({...a},{data:'BAUG'}),{code:'session/not-found'});
  const aborted = new AbortController(); aborted.abort();
  await assert.rejects(uploads.upload(a,{data:'BAUG'},aborted.signal), {name:'AbortError'});
  const encoded = await uploads.upload(a,{data:'BAUG',name:'peer.bin'});
  const bytes = new Uint8Array(65539).fill(7); bytes[0]=0; bytes[65538]=0;
  const stream = await uploads.uploadStream({sessionId:'a',name:'chunks',data:(async function*(){
    yield bytes.subarray(1,65538); yield Uint8Array.of(8,9);
  })()});
  assert.equal(stream.file.bytes,65539);
  let pulls=0;
  await assert.rejects(uploads.uploadStream({sessionId:'missing',data:(async function*(){
    pulls++; yield Uint8Array.of(1);
  })()}), {code:'session/not-found'});
  await assert.rejects(uploads.uploadImageStream({sessionId:'a',mediaType:'image/png',data:(async function*(){
    yield new Uint8Array(5); pulls++; yield Uint8Array.of(2);
  })()}), e => e.code === 'session/attachment-invalid' && e.details.reason === 'IMAGE_TOO_LARGE');
  assert.equal(pulls,0);
  const image = await uploads.uploadImageStream({sessionId:'a',mediaType:'image/png',data:(async function*(){
    yield Uint8Array.of(1); yield Uint8Array.of(2,3);
  })()});
  assert.equal(uploads.resolve(a,image.receiptId).encodedBytes,3);
  const admission = resolvePromptFileReceipts([native,image.receiptId,native].map(receiptId => ({type:'file',receiptId})),
    receiptId => uploads.resolve(a, receiptId));
  assert.deepEqual(admission.receiptIds,[native,image.receiptId]);
  assert.deepEqual(admission.content.map(x=>x.type),['file','image','file']);
  const accepted=uploads.bindPrompt(a,admission.receiptIds,'accepted');
  accepted.commit(); accepted.commit(); accepted[Symbol.dispose]();
  assert.throws(() => uploads.bindPrompt(a,[native,'unknown'],'partial'), e =>
    e.code === 'session/attachment-invalid' && e.details.reason === 'FILE_NOT_STAGED');
  const undo = uploads.bindPrompt(a,[native],'rolled-back');
  undo[Symbol.dispose](); undo.commit();
  uploads.retirePrompt(a,'rolled-back');
  uploads.bindPrompt(a,[encoded.receiptId],'prior').commit();
  uploads.bindPrompt(a,[encoded.receiptId],'abandoned');
  const started=Promise.withResolvers(), returned=Promise.withResolvers();
  const never = { [Symbol.asyncIterator]() {return this;},
    next(){started.resolve(); return new Promise(()=>{});}, return(){returned.resolve(true); return {done:true};} };
  const work=uploads.uploadStream({sessionId:'a',data:never});
  const cancelled=work.then(()=> 'completed', e=>e.name);
  await Promise.race([started.promise,work]);
  const cold = await uploads.uploadStream({sessionId:'cold',data:(async function*(){yield Uint8Array.of(10);})()});
  assert.equal(uploads.resolve(a,cold.receiptId),undefined);
  const receipts={encoded:encoded.receiptId,stream:stream.receiptId,image:image.receiptId,cold:cold.receiptId};
  globalThis.uploadReport={...receipts,receipts,cancelled,returned:returned.promise};
}
"#;

// Stop between the async response and the worker's synchronous acceptance.
// The intervening cancellation cannot be reproduced deterministically with
// an event-loop timer, so drive the production handler at those exact edges.
#[tokio::test]
async fn undelivered_receipts_are_revoked_individually() {
    let f = Fixture::new();
    let (a, _, facts) = f.activate("a");
    let (lease, host) = upload_bridge::handler("1".into(), f.uploads.clone(), f.agents.clone());
    let parameters = |id: &str| {
        json!({"generation":"1","ownerId":"consumer","uploadId":id,
        "agentId":"a","scopeKey":facts["scopeKey"],"request":encoded("handoff")})
    };
    let send = |id: &str| {
        let p = parameters(id);
        let host = host.clone();
        async move {
            assert!(
                host.call_sync("fileUploads/start", &p)
                    .unwrap()
                    .unwrap()
                    .is_null()
            );
            let response = host.call("fileUploads/upload", p).await.unwrap().unwrap();
            FileUploadReceiptId::new(response["receiptId"].as_str().unwrap())
        }
    };
    let accepted = send("kept").await;
    assert!(
        host.call_sync("fileUploads/accept", &parameters("kept"))
            .unwrap()
            .unwrap()
            .is_null()
    );
    assert!(f.uploads.resolve(&a, &accepted).is_some());
    let aborted = send("cancelled").await;
    assert!(
        host.call("fileUploads/abort", parameters("cancelled"))
            .await
            .unwrap()
            .unwrap()
            .is_null()
    );
    assert!(f.uploads.resolve(&a, &aborted).is_none());
    let exited = send("interrupted").await;
    host.worker_exited();
    assert!(f.uploads.resolve(&a, &exited).is_none());
    assert!(f.uploads.resolve(&a, &accepted).is_some());
    let pending = send("withdrawn").await;
    lease.close();
    assert!(f.uploads.resolve(&a, &pending).is_none());
    assert!(f.uploads.resolve(&a, &accepted).is_some());
    assert_eq!(f.store.encoded.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn accepted_receipt_must_still_belong_to_the_live_session() {
    let f = Fixture::new();
    let (old, object_id, facts) = f.activate("a");
    let (_lease, host) = upload_bridge::handler("1".into(), f.uploads.clone(), f.agents.clone());
    let parameters = |id: &str| {
        json!({"generation":"1","ownerId":"consumer","uploadId":id,
        "agentId":"a","scopeKey":facts["scopeKey"],"request":encoded("handoff")})
    };
    let pending = parameters("pending");
    host.call_sync("fileUploads/start", &pending).unwrap().unwrap();
    let saved = host.call("fileUploads/upload", pending.clone()).await.unwrap().unwrap();
    let receipt = FileUploadReceiptId::new(saved["receiptId"].as_str().unwrap());
    assert!(f.uploads.resolve(&old, &receipt).is_some());

    f.agents.live_registry().dispose(&"a".into());
    let (new, _, _) = f.activate("a");
    let newer = f.upload(&new, "newer").await;
    // The old disposal callback may lag behind the replacement. No handoff
    // may succeed just because the same textual ID is live again.
    assert!(host.call_sync("fileUploads/accept", &pending).unwrap().is_err());
    assert!(f.uploads.resolve(&old, &receipt).is_none());
    dispose(&f.uploads, object_id);
    assert!(f.uploads.resolve(&new, &newer).is_some());
}
