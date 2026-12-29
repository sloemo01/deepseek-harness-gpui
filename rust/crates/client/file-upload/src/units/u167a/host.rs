//! Host file-upload service: streamed intake and Session-owned staged receipts.
//!
//! The Cordis Agent, attachment, command, Connection, and Session services are
//! being migrated in other lanes.  The traits in this file are deliberately
//! narrow facades over exactly the behavior this oracle consumes.  In
//! particular, an Agent registry facade must return the same `Arc` for the same
//! live Agent because receipt publication checks exact receiver identity, and
//! `SessionKey` must be unique to one Session object (not merely one Session id).

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;
use serde_json::json;
use uuid::Uuid;

use crate::units::u167a::error::{
    CancellationToken, RemoteError, RemoteResult, StoreFailure, detail_object,
};
use crate::units::u167a::stream::ByteStream;
use crate::units::u167a::types::{
    AttachmentId, EncodedFileUploadRequest, FileAttachmentRef, FileUploadReceiptId, FileUploadValue,
    ImageAttachmentLimits, ImageAttachmentRef, ImageMediaType, ImageUploadValue,
    SaveImageAttachment, SessionId, StagedAttachment,
};

/// Opaque identity of one exact Session object.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SessionKey(pub String);

/// Narrow Agent facade consumed by file upload staging.
pub trait AgentFacade: Send + Sync {
    fn session_id(&self) -> SessionId;
    fn session_key(&self) -> SessionKey;
    fn is_subagent(&self) -> bool;
}

/// Live-Agent registry facade.  `get` must preserve object identity for one
/// live Agent by returning the same `Arc` on every lookup.
pub trait AgentRegistryFacade: Send + Sync {
    fn get(&self, session_id: &SessionId) -> Option<Arc<dyn AgentFacade>>;
}

/// File bytes passed to the attachment owner without aggregating them here.
pub struct SaveFileStreamAttachment {
    pub data: ByteStream,
    pub signal: Option<CancellationToken>,
    pub name: Option<String>,
}

/// Narrow durable attachment service facade consumed by the oracle.
#[async_trait]
pub trait AttachmentFacade: Send + Sync {
    fn image_limits(&self) -> ImageAttachmentLimits;

    async fn admit_encoded_file(
        &self,
        data: String,
        name: Option<String>,
    ) -> Result<FileAttachmentRef, StoreFailure>;

    async fn save_file_stream(
        &self,
        request: SaveFileStreamAttachment,
    ) -> Result<FileAttachmentRef, StoreFailure>;

    /// Return one reference per input, in input order.
    async fn save_images(
        &self,
        inputs: Vec<SaveImageAttachment>,
    ) -> Result<Vec<ImageAttachmentRef>, StoreFailure>;
}

/// Resolver used when a raw upload addresses a cold Session.
#[async_trait]
pub trait AgentResolver: Send + Sync {
    async fn resolve(&self, session_id: SessionId)
    -> Result<Arc<dyn AgentFacade>, HostUploadError>;
}

/// Host operation failure.  The TypeScript oracle rejects with a typed Remote
/// error for business failures, but pre-storage cancellation and resolver
/// exceptions are ordinary exceptions.  Exception strings must already use the
/// oracle's `String(error)` / `error.message` spelling expected by the HTTP
/// boundary, which preserves that distinction when it serializes failures.
#[derive(Clone, Debug, PartialEq)]
pub enum HostUploadError {
    Remote(RemoteError),
    Exception(String),
}

impl HostUploadError {
    pub fn exception(error: impl fmt::Display) -> Self {
        Self::Exception(error.to_string())
    }

    pub fn remote_error(&self) -> Option<&RemoteError> {
        match self {
            Self::Remote(error) => Some(error),
            Self::Exception(_) => None,
        }
    }
}

impl From<RemoteError> for HostUploadError {
    fn from(error: RemoteError) -> Self {
        Self::Remote(error)
    }
}

impl fmt::Display for HostUploadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Remote(error) => error.fmt(f),
            Self::Exception(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for HostUploadError {}

pub type HostUploadResult<T> = Result<T, HostUploadError>;

/// Error produced when a second resolver is registered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolverAlreadyRegistered;

impl fmt::Display for ResolverAlreadyRegistered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("file-upload: Agent resolver is already registered")
    }
}

impl std::error::Error for ResolverAlreadyRegistered {}

/// Raw streamed file-upload request.
pub struct UploadStreamRequest {
    pub session_id: SessionId,
    pub data: ByteStream,
    pub signal: Option<CancellationToken>,
    pub name: Option<String>,
}

/// Raw streamed image-upload request.
pub struct UploadImageStreamRequest {
    pub session_id: SessionId,
    pub data: ByteStream,
    /// Caller-declared media type.  This remains a string at the boundary so an
    /// unsupported value reaches the same business error as the TypeScript host.
    pub media_type: String,
    pub signal: Option<CancellationToken>,
    pub name: Option<String>,
}

#[derive(Debug)]
struct StagedFileUpload {
    attachment: StagedAttachment,
    pending: bool,
    request_id: Option<String>,
}

type StagedFiles = HashMap<SessionKey, HashMap<FileUploadReceiptId, StagedFileUpload>>;

/// Registration disposer for the singular cold-Agent resolver.
pub struct AgentResolverRegistration {
    state: Arc<Mutex<Option<Arc<dyn AgentResolver>>>>,
    resolver: Arc<dyn AgentResolver>,
    disposed: bool,
}

impl Drop for AgentResolverRegistration {
    fn drop(&mut self) {
        if self.disposed {
            return;
        }
        self.disposed = true;
        if let Ok(mut current) = self.state.lock()
            && current
                .as_ref()
                .is_some_and(|resolver| Arc::ptr_eq(resolver, &self.resolver))
        {
            *current = None;
        }
    }
}

/// Prompt receipt binding that restores prior owners unless delivery commits it.
pub struct PromptFileBinding {
    staged_files: Arc<Mutex<StagedFiles>>,
    session_key: SessionKey,
    bound: Vec<(FileUploadReceiptId, Option<String>)>,
    settled: bool,
}

impl PromptFileBinding {
    /// Keep receipt bindings until queue or history observation retires them.
    pub fn commit(mut self) {
        self.settle(true);
        self.settled = true;
    }

    fn settle(&mut self, commit: bool) {
        let Ok(mut all) = self.staged_files.lock() else {
            return;
        };
        let Some(staged) = all.get_mut(&self.session_key) else {
            return;
        };
        for (receipt_id, previous) in &self.bound {
            if let Some(upload) = staged.get_mut(receipt_id) {
                if !commit {
                    upload.request_id = previous.clone();
                }
                upload.pending = false;
            }
        }
    }
}

impl Drop for PromptFileBinding {
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        self.settled = true;
        self.settle(false);
    }
}

/// Host service owning upload storage and receipts keyed by each receiving
/// Agent's exact Session object.
pub struct FileUploads {
    // 0 is an unscoped standalone service. Otherwise bit zero marks a
    // withdrawn provider; all transitions are serialized with staging.
    generation: AtomicU64,
    attachments: Arc<dyn AttachmentFacade>,
    agents: Arc<dyn AgentRegistryFacade>,
    staged_files: Arc<Mutex<StagedFiles>>,
    agent_resolution: Arc<Mutex<Option<Arc<dyn AgentResolver>>>>,
}

impl FileUploads {
    pub fn new(
        attachments: Arc<dyn AttachmentFacade>,
        agents: Arc<dyn AgentRegistryFacade>,
    ) -> Self {
        Self {
            generation: AtomicU64::new(0),
            attachments,
            agents,
            staged_files: Arc::new(Mutex::new(HashMap::new())),
            agent_resolution: Arc::new(Mutex::new(None)),
        }
    }

    /// Grant this receipt table to a newer provider only after withdrawal.
    pub fn begin_generation(&self, generation: u64) -> bool {
        let Some(next) = generation.checked_mul(2) else { return false };
        let Ok(table) = self.staged_files.lock() else { return false };
        let previous = self.generation.load(Ordering::Acquire);
        if next <= previous || (previous != 0 && previous & 1 == 0) || !table.is_empty() {
            return false;
        }
        self.generation.store(next, Ordering::Release);
        true
    }

    /// Revoke exactly one activation. A delayed release must never touch a
    /// replacement provider or the standalone, unscoped intake.
    pub fn close_generation(&self, generation: u64) -> bool {
        let Some(current) = generation.checked_mul(2) else { return false };
        let Ok(mut table) = self.staged_files.lock() else { return false };
        if current == 0 || self.generation.load(Ordering::Acquire) != current {
            return false;
        }
        self.generation.store(current | 1, Ordering::Release);
        table.clear();
        true
    }

    fn admission(&self) -> RemoteResult<u64> {
        let current = self.generation.load(Ordering::Acquire);
        if current & 1 != 0 {
            return Err(Self::unavailable());
        }
        Ok(current)
    }

    fn unavailable() -> RemoteError {
        RemoteError::new("gateway/service-unavailable", "fileUploads provider is no longer active", Default::default())
    }

    /// Register the ordinary-Session resolver used when a raw upload addresses
    /// a cold Session.  Dropping the registration removes exactly that resolver.
    pub fn register_agent_resolver(
        &self,
        resolver: Arc<dyn AgentResolver>,
    ) -> Result<AgentResolverRegistration, ResolverAlreadyRegistered> {
        let mut current = self
            .agent_resolution
            .lock()
            .map_err(|_| ResolverAlreadyRegistered)?;
        if current.is_some() {
            return Err(ResolverAlreadyRegistered);
        }
        *current = Some(resolver.clone());
        drop(current);
        Ok(AgentResolverRegistration {
            state: self.agent_resolution.clone(),
            resolver,
            disposed: false,
        })
    }

    /// Resolve and upload within one activation. An observed live receiver
    /// cannot be replaced by a later Session that reuses its wire identity.
    pub async fn upload_to(
        &self,
        id: &SessionId,
        observed_session: Option<&str>,
        request: EncodedFileUploadRequest,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> HostUploadResult<FileUploadValue> {
        let generation = self.admission()?;
        let agent = if let Some(expected) = observed_session {
            self.agents.get(id).filter(|agent| agent.session_key().0 == expected)
                .ok_or_else(|| RemoteError::new("session/not-found", "upload receiver was disposed",
                    detail_object(json!({"sessionId": id.as_str()}))))?
        } else {
            self.resolve_agent(id).await?
        };
        self.upload_in_generation(generation, agent, request, cancelled).await
    }

    /// Persist one encoded upload and stage it under the Agent receiver selected
    /// by Typert.
    pub async fn upload(
        &self,
        agent: Arc<dyn AgentFacade>,
        request: EncodedFileUploadRequest,
        signal: Option<CancellationToken>,
    ) -> HostUploadResult<FileUploadValue> {
        let generation = self.admission()?;
        if let Some(signal) = &signal {
            signal
                .throw_if_aborted()
                .map_err(HostUploadError::exception)?;
        }
        self.upload_in_generation(generation, agent, request, &|| {
            signal.as_ref().is_some_and(CancellationToken::is_cancelled)
        }).await
    }

    async fn upload_in_generation(
        &self,
        generation: u64,
        agent: Arc<dyn AgentFacade>,
        request: EncodedFileUploadRequest,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> HostUploadResult<FileUploadValue> {
        if cancelled() {
            return Err(RemoteError::cancelled().into());
        }
        if self.admission()? != generation {
            return Err(Self::unavailable().into());
        }
        let attachments = self.attachments.clone();
        let file = self
            .store(&agent, async move {
                attachments
                    .admit_encoded_file(request.data, request.name)
                    .await
            })
            .await?;
        let receipt_id = self.stage(
            generation,
            cancelled,
            &agent,
            StagedAttachment::File {
                attachment: file.clone(),
            },
        )?;
        Ok(FileUploadValue { receipt_id, file })
    }

    /// Persist raw chunks for one Session without aggregating the upload.
    pub async fn upload_stream(
        &self,
        request: UploadStreamRequest,
    ) -> HostUploadResult<FileUploadValue> {
        let generation = self.admission()?;
        let abort = request.signal.clone();
        let cancelled = || abort.as_ref().is_some_and(CancellationToken::is_cancelled);
        if cancelled() {
            return Err(RemoteError::cancelled().into());
        }
        let agent = self.resolve_agent(&request.session_id).await?;
        if self.admission()? != generation {
            return Err(Self::unavailable().into());
        }
        if cancelled() {
            return Err(RemoteError::cancelled().into());
        }
        let attachments = self.attachments.clone();
        let file = self
            .store(&agent, async move {
                attachments
                    .save_file_stream(SaveFileStreamAttachment {
                        data: request.data,
                        signal: request.signal,
                        name: request.name,
                    })
                    .await
            })
            .await?;
        let receipt_id = self.stage(
            generation,
            &cancelled,
            &agent,
            StagedAttachment::File {
                attachment: file.clone(),
            },
        )?;
        Ok(FileUploadValue { receipt_id, file })
    }

    /// Persist one prompt image the way prompt admission would, while never
    /// publishing a receipt for an upload cancelled before storage completes.
    pub async fn upload_image_stream(
        &self,
        request: UploadImageStreamRequest,
    ) -> HostUploadResult<ImageUploadValue> {
        let generation = self.admission()?;
        let abort = request.signal.clone();
        let cancelled = || abort.as_ref().is_some_and(CancellationToken::is_cancelled);
        if cancelled() {
            return Err(RemoteError::cancelled().into());
        }
        let agent = self.resolve_agent(&request.session_id).await?;
        if self.admission()? != generation {
            return Err(Self::unavailable().into());
        }
        if cancelled() {
            return Err(RemoteError::cancelled().into());
        }
        let limits = self.attachments.image_limits();
        let Some(media_type) = limits
            .media_types
            .iter()
            .copied()
            .find(|media_type| media_type.as_str() == request.media_type)
        else {
            return Err(RemoteError::attachment_invalid(
                format!(
                    "Image type {} is not accepted by this deployment.",
                    request.media_type
                ),
                "UNSUPPORTED_IMAGE_TYPE",
            )
            .into());
        };
        let attachments = self.attachments.clone();
        let name = request.name;
        let signal = request.signal;
        let limit = limits.max_image_bytes.min(limits.max_message_image_bytes);
        let staged = self
            .store(&agent, async move {
                let data = read_at_most(request.data, limit, signal.clone()).await?;
                if let Some(signal) = &signal {
                    signal.throw_if_aborted()?;
                }
                let refs = attachments
                    .save_images(vec![SaveImageAttachment {
                        data: data.clone(),
                        media_type,
                        name,
                    }])
                    .await?;
                if let Some(signal) = &signal {
                    signal.throw_if_aborted()?;
                }
                let Some(attachment) = refs.into_iter().next() else {
                    return Err(StoreFailure::Internal(
                        "attachment service returned no image reference".to_owned(),
                    ));
                };
                Ok(StagedAttachment::Image {
                    attachment,
                    encoded_bytes: data.len() as u64,
                })
            })
            .await?;
        let StagedAttachment::Image { attachment, .. } = &staged else {
            return Err(RemoteError::internal(
                "file upload image storage returned a non-image attachment",
            )
            .into());
        };
        let image = attachment.clone();
        let receipt_id = self.stage(generation, &cancelled, &agent, staged)?;
        Ok(ImageUploadValue { receipt_id, image })
    }

    /// Resolve one staged receipt for the receiving Agent's exact Session.
    pub fn resolve(
        &self,
        agent: &Arc<dyn AgentFacade>,
        receipt_id: &FileUploadReceiptId,
    ) -> Option<StagedAttachment> {
        self.staged_files
            .lock()
            .ok()?
            .get(&agent.session_key())?
            .get(receipt_id)
            .map(|upload| upload.attachment.clone())
    }

    /// A worker can acknowledge storage after its receiving session closed.
    /// Check the exact receipt against the current session object under the
    /// same lock as stage and disposal, not just the reusable session ID.
    pub fn can_deliver_receipt(&self, session: &SessionId, receipt: &FileUploadReceiptId) -> bool {
        let Ok(table) = self.staged_files.lock() else { return false };
        let Some(agent) = self.agents.get(session) else { return false };
        table.get(&agent.session_key())
            .and_then(|rows| rows.get(receipt))
            .is_some_and(|row| !row.pending && row.request_id.is_none())
    }

    /// Withdraw an unclaimed result when the calling transport disappeared
    /// after publication. The UUID comes only from the just-completed save.
    pub fn revoke_receipt(&self, receipt: &FileUploadReceiptId) -> bool {
        let Ok(mut table) = self.staged_files.lock() else { return false };
        let Some(owner) = table.iter().find_map(|(owner, rows)| {
            rows.get(receipt).filter(|row| row.request_id.is_none() && !row.pending)
                .map(|_| owner.clone())
        }) else { return false };
        if let Some(rows) = table.get_mut(&owner) {
            rows.remove(receipt);
            if rows.is_empty() {
                table.remove(&owner);
            }
        }
        true
    }

    /// Bind receipts while one prompt enters an Agent inbox.  All receipts are
    /// validated before any binding mutates, matching the oracle's two-phase map.
    pub fn bind_prompt(
        &self,
        agent: &Arc<dyn AgentFacade>,
        receipt_ids: &[FileUploadReceiptId],
        request_id: impl Into<String>,
    ) -> RemoteResult<PromptFileBinding> {
        let request_id = request_id.into();
        let session_key = agent.session_key();
        let mut all = self
            .staged_files
            .lock()
            .map_err(|_| RemoteError::internal("file upload staged state is poisoned"))?;
        let staged = all.get_mut(&session_key);
        let mut bound = Vec::with_capacity(receipt_ids.len());
        for receipt_id in receipt_ids {
            let upload = staged
                .as_ref()
                .and_then(|staged| staged.get(receipt_id))
                // A guard which can still roll back must not clobber a newer claim.
                .filter(|upload| !upload.pending)
                .ok_or_else(file_not_staged)?;
            bound.push((receipt_id.clone(), upload.request_id.clone()));
        }
        if let Some(staged) = staged {
            for (receipt_id, _) in &bound {
                if let Some(upload) = staged.get_mut(receipt_id) {
                    upload.pending = true;
                    upload.request_id = Some(request_id.clone());
                }
            }
        }
        drop(all);
        Ok(PromptFileBinding {
            staged_files: self.staged_files.clone(),
            session_key,
            bound,
            settled: false,
        })
    }

    /// Retire every receipt accepted by one removed queue occurrence.
    pub fn retire_prompt(&self, agent: &Arc<dyn AgentFacade>, request_id: &str) {
        self.retire(&agent.session_key(), request_id);
    }

    /// Observation hook for a `user/message` Session event.  Numeric or absent
    /// rpc identities must be passed as `None`; only strings retire receipts.
    pub fn observe_user_message_source(&self, session_key: &SessionKey, rpc_id: Option<&str>) {
        if let Some(request_id) = rpc_id {
            self.retire(session_key, request_id);
        }
    }

    /// Exact event observation logic for a serializable Session event envelope.
    /// Only `user/message` events whose source is a user and whose `rpcId` is a
    /// string retire receipts; numeric and absent rpc identities are ignored.
    pub fn observe_session_event_value(&self, session_key: &SessionKey, event: &serde_json::Value) {
        if event.get("type").and_then(serde_json::Value::as_str) != Some("user/message") {
            return;
        }
        let source = event.get("data").and_then(|data| data.get("source"));
        if source
            .and_then(|source| source.get("kind"))
            .and_then(serde_json::Value::as_str)
            != Some("user")
        {
            return;
        }
        if let Some(rpc_id) = source
            .and_then(|source| source.get("rpcId"))
            .and_then(serde_json::Value::as_str)
        {
            self.retire(session_key, rpc_id);
        }
    }

    /// Whether a session holds an uploaded file that no prompt has taken yet,
    /// such as one attached to an unsent draft.
    pub fn has_unsent(&self, session_key: &SessionKey) -> bool {
        self.staged_files.lock().is_ok_and(|all| {
            all.get(session_key)
                .is_some_and(|rows| rows.values().any(|row| row.request_id.is_none()))
        })
    }

    /// The stored file behind each receipt. A message box or a queued prompt
    /// can still send it, and no log names it yet.
    pub fn staged_attachments(&self) -> Vec<AttachmentId> {
        let all = self.staged_files.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let rows = all.values().flat_map(HashMap::values);
        rows.map(|row| match &row.attachment {
            StagedAttachment::File { attachment } => attachment.attachment_id.clone(),
            StagedAttachment::Image { attachment, .. } => attachment.attachment_id.clone(),
        })
        .collect()
    }

    /// Session-disposal hook corresponding to the oracle's WeakMap cleanup.
    pub fn dispose_session(&self, session_key: &SessionKey) {
        if let Ok(mut all) = self.staged_files.lock() {
            all.remove(session_key);
        }
    }

    async fn store<T, F>(&self, agent: &Arc<dyn AgentFacade>, save: F) -> RemoteResult<T>
    where
        F: Future<Output = Result<T, StoreFailure>> + Send,
    {
        self.assert_ordinary_agent(agent)?;
        save.await.map_err(Self::map_store_failure)
    }

    fn map_store_failure(error: StoreFailure) -> RemoteError {
        match error {
            StoreFailure::Remote(error) => error,
            StoreFailure::Attachment { code, message } => {
                RemoteError::attachment_invalid(message, &code)
            }
            StoreFailure::Internal(message) => RemoteError::new(
                "gateway/internal",
                format!("failed to store file upload: {message}"),
                Default::default(),
            ),
        }
    }

    fn stage(
        &self,
        generation: u64,
        cancelled: &(dyn Fn() -> bool + Sync),
        agent: &Arc<dyn AgentFacade>,
        attachment: StagedAttachment,
    ) -> RemoteResult<FileUploadReceiptId> {
        // Keep the receipt table locked across the live-Agent check and insertion.
        // Session disposal takes the same lock, so a disposal ordered after a
        // successful check cannot miss the receipt the way it could if the two
        // operations were separate.  This preserves the oracle's synchronous
        // `stage()` transaction in a multi-threaded runtime.
        let mut all = self
            .staged_files
            .lock()
            .map_err(|_| RemoteError::internal("file upload staged state is poisoned"))?;
        if self.admission()? != generation {
            return Err(Self::unavailable());
        }
        let not_found = || {
            RemoteError::new(
                "session/not-found",
                format!(
                    "session \"{}\" was disposed before its file upload completed",
                    agent.session_id()
                ),
                detail_object(json!({ "sessionId": agent.session_id().as_str() })),
            )
        };
        let live = self.agents.get(&agent.session_id()).ok_or_else(not_found)?;
        if !Arc::ptr_eq(&live, agent) {
            return Err(not_found());
        }
        if cancelled() {
            return Err(RemoteError::cancelled());
        }
        let staged = all.entry(agent.session_key()).or_default();
        let receipt_id = FileUploadReceiptId::new(Uuid::new_v4().to_string());
        staged.insert(
            receipt_id.clone(),
            StagedFileUpload {
                attachment,
                pending: false,
                request_id: None,
            },
        );
        Ok(receipt_id)
    }

    async fn resolve_agent(
        &self,
        session_id: &SessionId,
    ) -> HostUploadResult<Arc<dyn AgentFacade>> {
        if let Some(live) = self.agents.get(session_id) {
            return Ok(live);
        }
        let resolver = self
            .agent_resolution
            .lock()
            .ok()
            .and_then(|current| current.clone());
        match resolver {
            Some(resolver) => resolver.resolve(session_id.clone()).await,
            None => Err(RemoteError::new(
                "session/not-found",
                format!("session \"{session_id}\" is not attached"),
                detail_object(json!({ "sessionId": session_id.as_str() })),
            )
            .into()),
        }
    }

    fn assert_ordinary_agent(&self, agent: &Arc<dyn AgentFacade>) -> RemoteResult<()> {
        if agent.is_subagent() {
            return Err(RemoteError::new(
                "subagent/attachment-invalid",
                "subagent conversations do not accept file uploads",
                detail_object(json!({ "reason": "SUBAGENT_FILE_UNSUPPORTED" })),
            ));
        }
        Ok(())
    }

    fn retire(&self, session_key: &SessionKey, request_id: &str) {
        let Ok(mut all) = self.staged_files.lock() else {
            return;
        };
        let Some(staged) = all.get_mut(session_key) else {
            return;
        };
        let receipts: Vec<FileUploadReceiptId> = staged
            .iter()
            .filter_map(|(receipt_id, upload)| {
                (upload.request_id.as_deref() == Some(request_id)).then(|| receipt_id.clone())
            })
            .collect();
        for receipt_id in receipts {
            staged.remove(&receipt_id);
        }
        if staged.is_empty() {
            all.remove(session_key);
        }
    }
}

/// Command receipt resolution: commands accept staged files only; an image
/// receipt is intentionally unknown to them.
pub fn resolve_command_file_receipt(
    uploads: &FileUploads,
    agent: &Arc<dyn AgentFacade>,
    receipt_id: &FileUploadReceiptId,
) -> Option<FileAttachmentRef> {
    match uploads.resolve(agent, receipt_id) {
        Some(StagedAttachment::File { attachment }) => Some(attachment),
        _ => None,
    }
}

/// Collect one body of at most `limit` bytes, refusing it as soon as it passes
/// the limit and checking cancellation once per received chunk.
pub async fn read_at_most(
    mut data: ByteStream,
    limit: u64,
    signal: Option<CancellationToken>,
) -> Result<Bytes, StoreFailure> {
    let mut bytes = Vec::new();
    let mut length = 0_u64;
    loop {
        let item = match &signal {
            Some(signal) => tokio::select! {
                biased;
                _ = signal.cancelled() => return Err(StoreFailure::abort()),
                item = data.next() => item,
            },
            None => data.next().await,
        };
        let Some(item) = item else { break };
        let chunk = item.map_err(StoreFailure::internal)?;
        length = length.saturating_add(chunk.len() as u64);
        if length > limit {
            return Err(StoreFailure::Remote(RemoteError::attachment_invalid(
                "Image exceeds the configured byte limit.",
                "IMAGE_TOO_LARGE",
            )));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Bytes::from(bytes))
}

pub fn file_not_staged() -> RemoteError {
    RemoteError::attachment_invalid("File was not uploaded for this session.", "FILE_NOT_STAGED")
}

/// Intake surface consumed by the HTTP route adapter.
#[async_trait]
pub trait FileUploadIntake: Send + Sync {
    async fn upload_stream(
        &self,
        request: UploadStreamRequest,
    ) -> HostUploadResult<FileUploadValue>;
    async fn upload_image_stream(
        &self,
        request: UploadImageStreamRequest,
    ) -> HostUploadResult<ImageUploadValue>;
}

#[async_trait]
impl FileUploadIntake for FileUploads {
    async fn upload_stream(
        &self,
        request: UploadStreamRequest,
    ) -> HostUploadResult<FileUploadValue> {
        FileUploads::upload_stream(self, request).await
    }

    async fn upload_image_stream(
        &self,
        request: UploadImageStreamRequest,
    ) -> HostUploadResult<ImageUploadValue> {
        FileUploads::upload_image_stream(self, request).await
    }
}

/// Convenience constructor for the exact media-type enum when integration has
/// already validated a media type.  Runtime request parsing deliberately keeps
/// strings so unsupported input receives `UNSUPPORTED_IMAGE_TYPE`.
pub fn image_media_type(value: &str) -> Option<ImageMediaType> {
    ImageMediaType::parse(value)
}
