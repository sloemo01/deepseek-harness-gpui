//! Narrow transport facades consumed by the Session object layer.
//!
//! The generated Typert Remote implementation is owned by another migration
//! unit.  This module names exactly the operations `session-controller` uses;
//! integration agents adapt the generated client to these traits without
//! changing object-layer behavior.

use super::events::SessionEventLikeEntry;
use super::wire::*;
use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Notify;

/// Cancellation token used at client API boundaries while the Typert owner is
/// being ported.  It models AbortSignal's synchronous cancellation bit plus an
/// awaitable abort edge.
#[derive(Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub async fn cancelled(&self) {
        if let Some(waiter) = self.cancellation_waiter() {
            waiter.await;
        }
    }

    fn cancellation_waiter(&self) -> Option<impl std::future::Future<Output = ()> + '_> {
        // notify_waiters records an edge for futures created before the broadcast,
        // including ones that have not yet been polled.
        let waiter = self.notify.notified();
        (!self.is_cancelled()).then_some(waiter)
    }

    pub fn throw_if_cancelled(&self) -> RemoteResult<()> {
        if self.is_cancelled() {
            Err(RemoteFailure::cancelled("operation was aborted"))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
#[tokio::test(flavor = "current_thread")]
async fn cancellation_between_check_and_first_poll_wakes_every_waiter() {
    let token = CancelToken::new();
    let mut first = Box::pin(token.cancellation_waiter().unwrap());
    let mut second = Box::pin(token.cancellation_waiter().unwrap());
    let mut blocked = Box::pin(token.cancelled());
    assert!(futures::poll!(&mut blocked).is_pending());
    token.cancel();
    assert!(futures::poll!(&mut first).is_ready());
    assert!(futures::poll!(&mut second).is_ready());
    assert!(futures::poll!(&mut blocked).is_ready());
    assert!(token.cancellation_waiter().is_none());
}

/// One contiguous journal update already reconciled by the Remote stream.
#[derive(Clone, Debug)]
pub enum SessionJournalChange {
    Replace {
        entries: Vec<SessionEventLikeEntry>,
        has_more: bool,
        projections: Option<SessionProjectionBaseline>,
        assistant_stream: Option<SessionAssistantStreamBaseline>,
    },
    Prepend {
        entries: Vec<SessionEventLikeEntry>,
        has_more: bool,
    },
    Append {
        entry: SessionWireEvent,
    },
    AssistantStream {
        frame: SessionAssistantStreamFrame,
    },
}

pub type JournalListener = Arc<dyn Fn(SessionJournalChange) + Send + Sync + 'static>;
pub type StreamFailureListener = Arc<dyn Fn(RemoteFailure) + Send + Sync + 'static>;

/// Backward history/follow stream owned by one open Session generation.
#[async_trait]
pub trait SessionEventStream: Send + Sync {
    async fn open(&self, options: SessionPageOptions) -> RemoteResult<()>;
    async fn prepend(&self, options: SessionPrependOptions) -> RemoteResult<()>;
    fn buffer_older(&self, entries: Vec<SessionEventLikeEntry>, first_seq: i64, has_more: bool);
    fn restart(&self);
    async fn dispose(&self);
}

#[derive(Clone, Debug)]
pub struct SessionPageOptions {
    pub max_messages: usize,
    pub turn_window: SessionTurnWindow,
}

#[derive(Clone, Debug)]
pub struct SessionPrependOptions {
    pub before_seq: i64,
    pub max_messages: usize,
    pub turn_window: SessionTurnWindow,
}

/// Factory seam supplied by the transport migration unit.
pub trait SessionEventStreamFactory: Send + Sync {
    fn create(
        &self,
        address: SessionAddress,
        publish: JournalListener,
        failed: StreamFailureListener,
    ) -> Arc<dyn SessionEventStream>;
}

/// Generated `session.*` Remote namespace facade.
#[async_trait]
pub trait SessionNamespace: Send + Sync {
    async fn prompt(
        &self,
        request: SessionPromptRequest,
        signal: Option<CancelToken>,
    ) -> RemoteResult<SessionPromptValue>;
    async fn attachment(
        &self,
        request: SessionAttachmentRequest,
    ) -> RemoteResult<SessionAttachmentValue>;
    async fn update_queue(
        &self,
        request: SessionUpdateQueueRequest,
    ) -> RemoteResult<SessionUpdateQueueValue>;
    async fn cancel(&self, request: SessionCancelRequest) -> RemoteResult<SessionCancelValue>;
    async fn rename(&self, request: SessionRenameRequest) -> RemoteResult<SessionRenameValue>;
    async fn list(&self, request: SessionListRequest) -> RemoteResult<SessionListValue>;
    async fn search(
        &self,
        request: SessionSearchRequest,
        signal: Option<CancelToken>,
    ) -> RemoteResult<SessionSearchValue>;
    async fn create(&self, request: SessionCreateRequest) -> RemoteResult<SessionCreateValue>;
    async fn model_catalog(&self) -> RemoteResult<ModelCatalog>;
    async fn select_model(
        &self,
        request: SessionSelectModelRequest,
    ) -> RemoteResult<SessionSelectModelValue>;
    async fn fork(&self, request: SessionForkRequest) -> RemoteResult<SessionForkValue>;
    async fn projections(
        &self,
        request: SessionProjectionsRequest,
        signal: Option<CancelToken>,
    ) -> RemoteResult<Option<SessionProjectionsValue>>;
}

/// Direct-subagent continuation route facade.
#[async_trait]
pub trait SubagentsNamespace: Send + Sync {
    async fn prompt(
        &self,
        request: SubagentPromptRequest,
        signal: Option<CancelToken>,
    ) -> RemoteResult<()>;
    async fn interrupt_by_user(&self, child_session_id: SessionId) -> RemoteResult<()>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubagentPromptRequest {
    pub request_id: SessionRequestId,
    pub child_session_id: SessionId,
    pub delivery: PromptMode,
    pub content: Vec<PromptContentPart>,
    pub client_time_zone: Option<String>,
}

/// Slash-command execution facade.
#[async_trait]
pub trait CommandsNamespace: Send + Sync {
    /// `Ok(Some(_))` is a matched command admission; `Ok(None)` is no match.
    /// `submitted_attachments` is the generated Remote method's third positional
    /// argument, already carrying the oracle's wire JSON element shape.
    async fn execute(
        &self,
        session_id: SessionId,
        line: String,
        submitted_attachments: Vec<Value>,
    ) -> RemoteResult<Option<Value>>;

    /// Forward one typed oracle `submittedAttachments` array without dropping
    /// or interpreting it. Implementors ordinarily override only [`execute`];
    /// serialization of this closed string-only shape cannot fail in practice,
    /// but a serializer failure is reported loudly rather than silently
    /// converting the invocation into an attachmentless command.
    async fn execute_with_attachments(
        &self,
        session_id: SessionId,
        line: String,
        attachments: Vec<CommandSubmitAttachment>,
    ) -> RemoteResult<Option<Value>> {
        let mut submitted_attachments = Vec::with_capacity(attachments.len());
        for attachment in &attachments {
            submitted_attachments.push(serde_json::to_value(attachment).map_err(|error| {
                RemoteFailure::internal(format!(
                    "command attachment was not JSON serializable: {error}"
                ))
            })?);
        }
        self.execute(session_id, line, submitted_attachments).await
    }
}

/// Complete remote dependency bundle shared by every Session object.
#[derive(Clone)]
pub struct SessionRemotes {
    pub session: Arc<dyn SessionNamespace>,
    pub subagents: Arc<dyn SubagentsNamespace>,
    pub commands: Arc<dyn CommandsNamespace>,
    pub event_streams: Arc<dyn SessionEventStreamFactory>,
}
