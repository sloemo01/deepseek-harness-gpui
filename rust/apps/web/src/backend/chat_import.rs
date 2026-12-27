//! Desktop compatibility adapter for the documented chat-export ZIP route.
//! The desktop WebServer delivers a buffered request (64 MiB transport cap),
//! not the streaming body required for rc.4's multi-GiB or account exports.
mod seat;
pub(super) use seat::DesktopSeat;
use super::JsonlSessionPersistence;
use super::{
    BrowserBackend, CoreSessionHeader, EventEnvelope, SessionPersistence, TypertGatewayDispatcher,
    internal, js_remote, js_remote_call, js_remote_failure, register_unary,
    require_js_remote_owner,
};
use async_trait::async_trait;
use dsh_boot_app_boot::units::u093a::port::b14::chat_import as import;
use dsh_cordis::js_bridge::{JsCompatFacade, JsRemoteReply, JsRemoteRequest};
use dsh_host_webserver::units::u007c::{
    WebAuthPolicy, WebAuthenticationRule, WebResourceRequest, WebResourceRoute, WebResponse,
    WebRouteKind, WebServer, resource,
};
use import::{
    DeepseekChatImportLine as Line, DeepseekChatImportResponse as Outcome,
    DeepseekChatImportWorkspace, ImportCancellation, ImportFailure,
};
use serde_json::{Value, json};
use std::{
    io::{Read, Seek, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const MAX_UPLOAD: usize = 32 * 1024 * 1024;
const MAX_ENTRY: u64 = 16 * 1024 * 1024;
const MAX_EXPANDED: u64 = 128 * 1024 * 1024;
const MAX_SESSIONS: usize = 1000;
const MAX_INDEX_ROWS: usize = 4096;
const MAX_INDEX_BYTES: u64 = 2 * 1024 * 1024;
const LIMITS: &str = "deepseekChatImport/limits";

/// Install only one descriptor. An existing profile route keeps the original
/// JS receiver, including its cancellation and account capability negotiation.
pub(super) fn register_limits(
    dispatcher: &mut TypertGatewayDispatcher,
    ready: Arc<AtomicBool>,
    bridge: Option<Arc<JsCompatFacade>>,
) {
    if dispatcher.claims_endpoint(LIMITS) {
        return;
    }
    register_unary(
        dispatcher,
        "deepseekChatImport",
        "limits",
        vec![],
        Arc::new(move |args, invocation| {
            let ready = ready.clone();
            let bridge = bridge.clone();
            Box::pin(async move {
                if invocation.signal.is_cancelled() {
                    return Err(super::failure("gateway/cancelled", "the Remote call was cancelled"));
                }
                require_js_remote_owner(LIMITS, &invocation)?;
                if ready.load(Ordering::Acquire) {
                    return Ok(seat::limits());
                }
                let bridge = bridge.ok_or_else(|| {
                    super::failure(
                        "gateway/service-unavailable",
                        "Chat import is not installed",
                    )
                })?;
                let js = bridge.bridge().clone();
                let entry = js_remote(
                    "deepseekChatImport",
                    "deepseekChatImport",
                    "limits",
                    false,
                    true,
                    &[],
                );
                let id = uuid::Uuid::new_v4().to_string();
                let call = js_remote_call(&entry, args, id.clone());
                let reply = tokio::select! {
                    reply=js.invoke_remote(JsRemoteRequest::Call(call))=>reply,
                    ()=invocation.signal.wait()=>{
                        let _=js.abort_invocation(&id,invocation.signal.reason()).await;
                        return Err(super::failure("gateway/cancelled","the Remote call was cancelled"));
                    }
                };
                match reply.map_err(|e| internal(e.to_string()))? {
                    JsRemoteReply::Ok { value } => Ok(value),
                    other => Err(js_remote_failure(LIMITS, other)),
                }
            })
        }),
    );
}

fn is_owner(peer: &dsh_host_webserver::units::u007c::WebPeer) -> bool {
    peer.principal_kind.as_deref() == Some("owner") && !peer.signal.is_cancelled()
}

pub(crate) fn mount(server: &WebServer, backend: &Arc<BrowserBackend>) {
    if server.has_named_route(import::UPLOAD_PATH)
        || server.has_named_route("/api/deepseek-chat-import/account")
    {
        return;
    }
    let weak = Arc::downgrade(backend);
    let slot = Arc::new(tokio::sync::Semaphore::new(1));
    let lease = backend.chat_import_seat.lease(backend.chat_import_ready.clone());
    let held = lease.clone();
    let route = WebResourceRoute {
        kind: WebRouteKind::Exact,
        path: import::UPLOAD_PATH.to_owned(),
        auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
        resource: resource(move |request, peer| {
            let _ = &held; // Release the worker projection with this exact route.
            let backend = weak.upgrade();
            let slot = slot.clone();
            async move {
                let Some(peer) = peer.filter(is_owner) else {
                    return WebResponse::empty(403);
                };
                let Some(backend) = backend else {
                    return WebResponse::empty(503);
                };
                let signal = ImportCancellation::default();
                let stopped = request.signal.clone().unwrap_or_default();
                let pending = serve(backend, request, slot, signal.clone());
                tokio::pin!(pending);
                tokio::select! {
                    response=&mut pending=>response,
                    _=peer.signal.cancelled()=>{signal.cancel();pending.await},
                    _=stopped.cancelled()=>{signal.cancel();pending.await}
                }
            }
        }),
    };
    if let Ok(guard) = server.register_handler_resource(route) {
        backend.chat_import_seat.mounted(&lease, guard);
    }
}
fn answer(body: Vec<u8>) -> WebResponse {
    WebResponse::new(200, body)
        .header("content-type", "application/x-ndjson; charset=utf-8")
        .header("cache-control", "no-store, no-transform")
        .header("x-content-type-options", "nosniff")
}
fn refused(reason: &str) -> WebResponse {
    let line =
        json!({"type":"outcome","outcome":{"ok":false,"error":{"reason":reason,"message":reason}}});
    answer(format!("{line}\n").into_bytes())
}
fn target(request: &WebResourceRequest) -> Result<String, WebResponse> {
    if request.method != "POST" {
        return Err(WebResponse::empty(405));
    }
    let header = |name: &str| {
        request
            .headers
            .iter()
            .filter(|(h, _)| h.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>()
    };
    let types = header("content-type");
    if !matches!(types.as_slice(), [v] if v.split(';').next().unwrap_or_default().trim().eq_ignore_ascii_case("application/octet-stream"))
    {
        return Err(WebResponse::empty(415));
    }
    let declared = match header("content-length").as_slice() {
        [] => None,
        [length] => Some(length.parse::<u64>().map_err(|_| WebResponse::empty(400))?),
        _ => return Err(WebResponse::empty(400)),
    };
    if request.body.len() > MAX_UPLOAD || declared.is_some_and(|n| n > MAX_UPLOAD as u64) {
        return Err(refused("too-large"));
    }
    if declared.is_some_and(|n| n != request.body.len() as u64) {
        return Err(refused("unreadable-archive"));
    }
    let url = url::Url::parse(&request.url).map_err(|_| WebResponse::empty(400))?;
    let mut ids = url.query_pairs().filter(|(name, _)| name == "workspaceId");
    let Some((_, id)) = ids.next() else {
        return Err(WebResponse::empty(400));
    };
    if id.is_empty() || ids.next().is_some() {
        return Err(WebResponse::empty(400));
    }
    Ok(id.into_owned())
}

/// The staging file has no user-visible path. No ZIP member name is ever
/// resolved on disk. Bound the metadata and total expansion before writes.
fn stage(body: Vec<u8>) -> Result<Vec<u8>, &'static str> {
    if body.len() > MAX_UPLOAD {
        return Err("too-large");
    }
    let mut file = tempfile::tempfile().map_err(|_| "staging-failed")?;
    file.write_all(&body).map_err(|_| "staging-failed")?;
    let len = body.len();
    drop(body);
    file.rewind().map_err(|_| "staging-failed")?;
    let mut bytes = vec![0; len];
    file.read_exact(&mut bytes).map_err(|_| "staging-failed")?;
    let zip = import::ExportArchive::open(&bytes, MAX_ENTRY).map_err(|_| "unreadable-archive")?;
    let entries = zip.entries();
    if entries.len() > 8192
        || entries.iter().any(|entry| {
            entry.name.len() > 1024 || import::entry_size_error(entry, MAX_ENTRY).is_some()
        })
        || entries.iter().map(|entry| entry.original_size).sum::<u64>() > MAX_EXPANDED
    {
        return Err("too-large");
    }
    // maxSessions caps successful conversions, not the fallback search for
    // replacements. Bound the raw row count before parsing or deduplicating.
    if entries
        .iter()
        .any(|item| item.name == "chat_session_index.json" && item.original_size > MAX_INDEX_BYTES)
    {
        return Err("too-large");
    }
    if let Some(index) = zip
        .read("chat_session_index.json")
        .map_err(|_| "unreadable-archive")?
    {
        check_index(&index)?;
    }
    Ok(bytes)
}

fn check_index(index: &[u8]) -> Result<(), &'static str> {
    // Use IgnoredAny rather than expanding arbitrary metadata trees here.
    let rows: Vec<serde::de::IgnoredAny> =
        serde_json::from_slice(index).map_err(|_| "missing-index")?;
    if rows.len() > MAX_INDEX_ROWS {
        return Err("too-large");
    }
    Ok(())
}

async fn serve(
    backend: Arc<BrowserBackend>,
    request: WebResourceRequest,
    slot: Arc<tokio::sync::Semaphore>,
    signal: ImportCancellation,
) -> WebResponse {
    let id = match target(&request) {
        Ok(id) => id,
        Err(answer) => return answer,
    };
    let Ok(_claim) = slot.try_acquire_owned() else {
        return refused("busy");
    };
    let Some(workspace) = backend.workspace.get(&id.as_str().into()) else {
        return refused("workspace-not-found");
    };
    let dest = Arc::new(Destination {
        backend,
        id,
        path: workspace.path(),
    });
    let bytes = match tokio::task::spawn_blocking(move || stage(request.body)).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(reason)) => return refused(reason),
        Err(_) => return refused("staging-failed"),
    };
    let mut lines = Vec::new();
    let result = import::import_deepseek_chat_export(
        dest.clone(),
        import::DeepseekChatImportRequest {
            archive: &bytes,
            workspace: dest.as_ref(),
            limits: import::DeepseekChatImportDeploymentLimits {
                max_sessions: MAX_SESSIONS,
                max_entry_bytes: MAX_ENTRY,
                max_title_bytes: 80,
            },
            on_progress: &mut |done, total| {
                lines.extend(import::encode_line(&Line::Progress { done, total }))
            },
        },
        signal,
    )
    .await;
    let outcome = match result {
        Ok(value) => Outcome::Ok { value },
        Err(ImportFailure::Source(source)) => Outcome::Err {
            error: import::DeepseekChatImportErrorBody {
                reason: source.reason,
                message: String::new(),
            },
        },
        Err(ImportFailure::Cancelled) => return WebResponse::empty(408),
        Err(ImportFailure::Other(_)) => return WebResponse::empty(500),
    };
    lines.extend(import::encode_line(&Line::Outcome { outcome }));
    answer(lines)
}

/// The workspace registry is the only source of paths; neither URL nor ZIP
/// data can supply a cwd, session identity, parent, or destination filename.
struct Destination {
    backend: Arc<BrowserBackend>,
    id: String,
    path: String,
}
impl Destination {
    fn current(&self) -> Option<dsh_workspace_workspace::units::u036b::Workspace> {
        self.backend
            .workspace
            .get(&self.id.as_str().into())
            .filter(|row| row.path() == self.path)
    }
}
impl import::DeepseekChatImportDependencies for Destination {
    fn persistence(&self) -> &dyn import::ImportSessionPersistence {
        self
    }
    fn attachments(&self) -> Option<&dyn import::ImportAttachmentStore> {
        Some(self)
    }
    fn workspace_registered(&self, id: &str) -> bool {
        id == self.id && self.current().is_some()
    }
    fn create_id(&self) -> String {
        uuid::Uuid::new_v4().to_string()
    }
    fn warn(&self, _: &str) { /* Never log user archive content. */
    }
}
#[async_trait]
impl DeepseekChatImportWorkspace for Destination {
    fn id(&self) -> &str {
        &self.id
    }
    fn path(&self) -> &str {
        &self.path
    }
    async fn attach_session(&self, id: &str) -> Result<(), String> {
        let _mutation = self.backend.workspace_mutations.lock().await;
        let workspace = self.current().ok_or("workspace is no longer registered")?;
        // rc.4 importer.ts:557-563: attachment failure retains the complete
        // durable Session. The importer reports its ID in the skipped row,
        // rather than deleting data after publication or counting a success.
        workspace
            .attach_session(id)
            .await
            .map_err(|_| "workspace attachment failed")?;
        self.backend.emit_workspace_upsert(&workspace);
        Ok(())
    }
}
#[async_trait]
impl import::ImportAttachmentStore for Destination {
    async fn save_image(&self, input: import::SaveImageAttachment) -> Result<Value, String> {
        use dsh_attachment_attachment::units::u009a::SaveImageAttachment;
        let media_type = serde_json::from_value(Value::String(input.media_type))
            .map_err(|_| "unsupported image")?;
        let image = self
            .backend
            .export_store
            .save_image(SaveImageAttachment {
                data: input.data.into(),
                media_type,
                name: Some(input.name),
            })
            .await
            .map_err(|_| "image not admitted")?;
        serde_json::to_value(image).map_err(|_| "invalid image reference".into())
    }
}

#[async_trait]
impl import::ImportSessionPersistence for Destination {
    async fn create(
        &self,
        header: &import::ImportSessionHeader,
        signal: &ImportCancellation,
    ) -> Result<Box<dyn import::ImportSessionHandle>, String> {
        signal.check().map_err(|_| "cancelled")?;
        if self.current().is_none()
            || header.cwd != self.path
            || header.is_seeded
            || uuid::Uuid::parse_str(&header.id).is_err()
        {
            return Err("invalid destination".into());
        }
        let header: CoreSessionHeader =
            serde_json::from_value(json!(header)).map_err(|_| "invalid Session header")?;
        header
            .validate(None)
            .map_err(|_| "invalid Session header")?;
        let backend = self.backend.clone();
        Ok(Box::new(Writer {
            persistence: backend.persistence.clone(),
            header,
            signal: signal.clone(),
            staged: Seed::Empty,
            published: Box::new(move |header| {
                backend.remember_stored_header(header);
                if let Some(cwd) = &header.cwd {
                    backend
                        .session_cwds
                        .lock()
                        .expect("terminal session cwd map poisoned")
                        .insert(header.id.as_str().to_owned(), cwd.clone());
                }
            }),
        }))
    }
}

fn validate(header: &CoreSessionHeader, events: &[Value]) -> Result<Vec<EventEnvelope>, String> {
    let rows = events
        .iter()
        .map(|row| serde_json::from_value(row.clone()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "invalid converted Session events")?;
    dsh_session_session_persistence::validate_stored_events(header, &rows, None)
        .map_err(|_| "invalid converted Session log")?;
    Ok(rows)
}

// The importer always calls close, even after append/flush failure. Keep
// all provisional rows private until both have succeeded. Any error, drop,
// or cancellation before publication leaves no created Session to roll back.
enum Seed {
    Empty,
    Appended(Vec<EventEnvelope>),
    Ready(Vec<EventEnvelope>),
    Closed,
}
struct Writer {
    persistence: JsonlSessionPersistence,
    header: CoreSessionHeader,
    signal: ImportCancellation,
    staged: Seed,
    published: Box<dyn Fn(&CoreSessionHeader) + Send>,
}
#[async_trait]
impl import::ImportSessionHandle for Writer {
    async fn append(&mut self, events: &[Value]) -> Result<(), String> {
        let previous = std::mem::replace(&mut self.staged, Seed::Closed);
        if !matches!(previous, Seed::Empty) || events.is_empty() {
            return Err("invalid append".into());
        }
        self.signal.check().map_err(|_| "cancelled")?;
        self.staged = Seed::Appended(validate(&self.header, events)?);
        Ok(())
    }
    async fn flush(&mut self) -> Result<(), String> {
        let Seed::Appended(rows) = std::mem::replace(&mut self.staged, Seed::Closed) else {
            return Err("no pending append".into());
        };
        self.signal.check().map_err(|_| "cancelled")?;
        self.staged = Seed::Ready(rows);
        Ok(())
    }
    async fn close(&mut self) -> Result<(), String> {
        let Seed::Ready(rows) = std::mem::replace(&mut self.staged, Seed::Closed) else {
            return Ok(());
        };
        self.signal.check().map_err(|_| "cancelled")?;
        // JSONL create reserves the fresh identity only. Its first nonempty
        // append syncs header + all events to a private temp file, then links
        // exclusively (u020b::materialize). Never flush an empty handle or
        // delete by ID on error: another writer may already own that ID.
        let writer = self
            .persistence
            .create(self.header.clone(), Default::default())
            .await
            .map_err(|_| "could not create Session")?;
        let stored = writer.append(&rows).await;
        let closed = writer.close().await;
        // A directory-sync failure can follow the link. Such a complete
        // artifact has indeterminate durability, never a partial event prefix.
        stored.map_err(|_| {
            format!(
                "could not confirm storage of Session {}",
                self.header.id.as_str()
            )
        })?;
        closed.map_err(|_| "could not close Session")?;
        (self.published)(&self.header);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_host_webserver::units::u007c::WebPeer;
    #[test]
    fn owner_and_liveness_are_required() {
        let mut peer = WebPeer {
            id: "fixture".into(),
            signal: Default::default(),
            principal_kind: None,
        };
        assert!(!is_owner(&peer));
        peer.principal_kind = Some("guest".into());
        assert!(!is_owner(&peer));
        peer.principal_kind = Some("owner".into());
        assert!(is_owner(&peer));
        peer.signal.cancel();
        assert!(!is_owner(&peer));
    }
    #[test]
    fn only_one_destination_and_bounded_body_are_accepted() {
        let mut request = WebResourceRequest {
            method: "POST".into(),
            url: format!("http://x{}?workspaceId=one%20two", import::UPLOAD_PATH),
            headers: vec![("Content-Type".into(), "application/octet-stream".into())],
            body: vec![1, 2],
            signal: None,
            remote_addr: None,
            local_addr: None,
        };
        assert_eq!(target(&request).ok().as_deref(), Some("one two"));
        request
            .headers
            .push(("Content-Length".into(), (MAX_UPLOAD + 1).to_string()));
        assert!(
            String::from_utf8(target(&request).err().unwrap().body)
                .unwrap()
                .contains("too-large")
        );
        request.headers[1].1 = "1".into();
        assert!(target(&request).is_err());
        request.headers.pop();
        request.body = vec![0; MAX_UPLOAD + 1];
        assert!(
            String::from_utf8(target(&request).err().unwrap().body)
                .unwrap()
                .contains("too-large")
        );
        request.body.clear();
        request.url.push_str("&workspaceId=other");
        assert_eq!(target(&request).err().unwrap().status, 400);
        request.method = "GET".into();
        assert_eq!(target(&request).err().unwrap().status, 405);
    }
    #[test]
    fn private_staging_rejects_non_archives_and_never_extracts_members() {
        assert_eq!(stage(vec![1, 2]).unwrap_err(), "unreadable-archive");
        let mut empty = vec![0; 22];
        empty[..4].copy_from_slice(b"PK\x05\x06");
        assert_eq!(stage(empty.clone()).unwrap(), empty);
    }
    #[test]
    fn raw_index_rows_are_bounded_even_when_all_are_duplicates() {
        let mut rows = vec![json!({"id":"duplicate"}); MAX_INDEX_ROWS];
        assert!(check_index(&serde_json::to_vec(&rows).unwrap()).is_ok());
        rows.push(json!({"id":"duplicate"}));
        assert_eq!(
            check_index(&serde_json::to_vec(&rows).unwrap()),
            Err("too-large")
        );
        assert_eq!(check_index(b"{}"), Err("missing-index"));
    }

    #[tokio::test]
    async fn failed_stages_never_publish_and_collision_preserves_the_winner() {
        use import::ImportSessionHandle;
        let temp = tempfile::tempdir().unwrap();
        let persistence =
            JsonlSessionPersistence::open_root(temp.path(), super::super::JsonlCompression::Zstd)
                .unwrap();
        let mut header = CoreSessionHeader::new("fixture".into(), 42);
        header.cwd = Some(temp.path().display().to_string());
        let published = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let make = || {
            let count = published.clone();
            Writer {
                persistence: persistence.clone(),
                header: header.clone(),
                signal: ImportCancellation::default(),
                staged: Seed::Empty,
                published: Box::new(move |_| {
                    count.fetch_add(1, Ordering::SeqCst);
                }),
            }
        };
        let events = [json!({"type":"turn/start","seq":0,"time":42,"data":{"turn":1}})];
        let mut invalid = make();
        assert!(invalid.append(&[json!({})]).await.is_err());
        invalid.close().await.unwrap();
        let mut interrupted = make();
        interrupted.append(&events).await.unwrap();
        interrupted.signal.cancel();
        assert!(interrupted.flush().await.is_err());
        interrupted.close().await.unwrap();
        let mut cancelled = make();
        cancelled.append(&events).await.unwrap();
        cancelled.flush().await.unwrap();
        cancelled.signal.cancel();
        assert!(cancelled.close().await.is_err());
        assert!(persistence.list().await.unwrap().is_empty());
        assert!(!persistence.has_pending_session(&header.id));
        assert_eq!(published.load(Ordering::SeqCst), 0);
        let mut committed = make();
        committed.append(&events).await.unwrap();
        committed.flush().await.unwrap();
        assert!(persistence.list().await.unwrap().is_empty());
        committed.close().await.unwrap();
        committed.close().await.unwrap();
        let mut collision = make();
        let mut other = events.clone();
        other[0]["time"] = json!(43);
        collision.append(&other).await.unwrap();
        collision.flush().await.unwrap();
        assert!(collision.close().await.is_err());
        assert_eq!(published.load(Ordering::SeqCst), 1);
        let read = persistence
            .open(
                &header.id,
                dsh_session_session_persistence::SessionAccess::Read,
            )
            .await
            .unwrap();
        assert_eq!(
            read.read(0, None).await.unwrap().events,
            validate(&header, &events).unwrap()
        );
        read.close().await.unwrap();
    }

    #[tokio::test]
    async fn converted_seed_round_trips_through_an_isolated_jsonl_store() {
        let temp = tempfile::tempdir().unwrap();
        let persistence = super::super::JsonlSessionPersistence::open_root(
            temp.path(),
            super::super::JsonlCompression::Zstd,
        )
        .unwrap();
        let file=import::parse_session_file(&serde_json::to_vec(&json!({
            "id":"example", "title":"Fixture", "current_message_id":2,
            "inserted_at":"2026-01-01T00:00:00Z",
            "messages":[
                {"id":1,"parent_id":null,"role":"USER","status":"FINISHED","inserted_at":"2026-01-01T00:00:00Z","fragments":[{"type":"REQUEST","content":"hello"}]},
                {"id":2,"parent_id":1,"role":"ASSISTANT","status":"FINISHED","inserted_at":"2026-01-01T00:00:01Z","fragments":[{"type":"RESPONSE","content":"hi"}]}
            ]
        })).unwrap()).unwrap();
        let converted = import::convert_conversation(&file, &Default::default()).unwrap();
        let mut header = CoreSessionHeader::new("fixture".into(), converted.created_at as u64);
        header.cwd = Some(temp.path().display().to_string());
        let rows = validate(&header, &converted.events).unwrap();
        let mut bad = converted.events;
        bad[0]["seq"] = json!(77);
        assert!(validate(&header, &bad).is_err());
        let handle = persistence
            .create(header.clone(), Default::default())
            .await
            .unwrap();
        handle.append(&rows).await.unwrap();
        handle.flush().await.unwrap();
        handle.close().await.unwrap();
        let read = persistence
            .open(
                &header.id,
                dsh_session_session_persistence::SessionAccess::Read,
            )
            .await
            .unwrap();
        assert_eq!(read.read(0, None).await.unwrap().events, rows);
        read.close().await.unwrap();
    }
}
