use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dsh_prelude::async_trait;

use super::controller::{MessageFeedbackController, MessageFeedbackRemote};
use super::dialog::{FeedbackDialogController, FeedbackDialogTarget, FeedbackSubmit};
use super::types::{
    FeedbackRecord, FeedbackRemoteError, MessageFeedbackActionResult, MessageFeedbackError,
    SessionId,
};

/// Narrow Session-feedback remote facade.
#[async_trait]
pub trait SessionFeedbackRemote: Send + Sync {
    async fn record(
        &self,
        session_id: &SessionId,
        entry: FeedbackRecord,
    ) -> Result<(), FeedbackRemoteError>;
}

struct Router<R, S> {
    feedback: MessageFeedbackController<R>,
    session_remote: Arc<S>,
    session_id: SessionId,
}

#[async_trait]
impl<R: MessageFeedbackRemote + 'static, S: SessionFeedbackRemote> FeedbackSubmit for Router<R, S> {
    async fn submit(
        &self,
        target: FeedbackDialogTarget,
        entry: FeedbackRecord,
    ) -> MessageFeedbackActionResult {
        match target {
            FeedbackDialogTarget::Message { message_id, rating } => {
                self.feedback.rate(&message_id, rating, entry).await
            }
            FeedbackDialogTarget::Session => self
                .session_remote
                .record(&self.session_id, entry)
                .await
                .map_err(FeedbackRemoteError::into_action_error),
        }
    }
}

/// The per-session pair behind every entry of one session.
pub struct FeedbackSurface<R, S> {
    _session_remote: std::marker::PhantomData<fn() -> S>,
    /// Message-feedback object layer shared by every message control.
    pub feedback: MessageFeedbackController<R>,
    /// Dialog/toast state shared by overlay and message controls.
    pub dialog: FeedbackDialogController,
}

impl<R: MessageFeedbackRemote + 'static, S: SessionFeedbackRemote + 'static> FeedbackSurface<R, S> {
    pub fn new(remote: Arc<R>, session_remote: Arc<S>, session_id: impl Into<SessionId>) -> Self {
        let session_id = session_id.into();
        let feedback = MessageFeedbackController::new(remote, session_id.clone());
        let router = Router {
            feedback: feedback.clone(),
            session_remote,
            session_id,
        };
        Self {
            _session_remote: std::marker::PhantomData,
            feedback,
            dialog: FeedbackDialogController::new(Arc::new(router)),
        }
    }

    /// Reconnect invalidates only what was already read; cold sessions stay cold.
    pub async fn connection_reset(&self) {
        if self.feedback.snapshot().status != super::controller::MessageFeedbackStatus::Cold {
            let _ = self.feedback.resync().await;
        }
    }

    pub fn dispose(&self) {
        self.feedback.dispose();
        self.dialog.dispose();
    }
}

/// Session-keyed surface owner matching the browser plugin's `surfaces` map:
/// one object layer and one dialog are shared by every row and overlay entry in
/// that Session, while cold Sessions stay unread across reconnects.
pub struct FeedbackSurfaceRegistry<R, S> {
    remote: Arc<R>,
    session_remote: Arc<S>,
    surfaces: Mutex<HashMap<SessionId, Arc<FeedbackSurface<R, S>>>>,
}

impl<R: MessageFeedbackRemote + 'static, S: SessionFeedbackRemote + 'static>
    FeedbackSurfaceRegistry<R, S>
{
    pub fn new(remote: Arc<R>, session_remote: Arc<S>) -> Self {
        Self {
            remote,
            session_remote,
            surfaces: Mutex::new(HashMap::new()),
        }
    }

    /// Return the stable per-session pair, creating it on first use.
    pub fn surface_for(&self, session_id: impl Into<SessionId>) -> Arc<FeedbackSurface<R, S>> {
        let session_id = session_id.into();
        let mut surfaces = self.surfaces.lock().expect("feedback surfaces poisoned");
        surfaces
            .entry(session_id.clone())
            .or_insert_with(|| {
                Arc::new(FeedbackSurface::new(
                    Arc::clone(&self.remote),
                    Arc::clone(&self.session_remote),
                    session_id,
                ))
            })
            .clone()
    }

    /// Open the Session-scoped feedback draft without recording feedback.
    pub fn open_session(&self, session_id: impl Into<SessionId>) {
        self.surface_for(session_id)
            .dialog
            .open(FeedbackDialogTarget::Session);
    }

    /// Reconnect invalidates only Sessions already seeded; cold Sessions stay cold.
    pub async fn connection_reset(&self) {
        let surfaces = self
            .surfaces
            .lock()
            .expect("feedback surfaces poisoned")
            .values()
            .cloned()
            .collect::<Vec<_>>();
        dsh_prelude::futures::future::join_all(
            surfaces
                .into_iter()
                .map(|surface| async move { surface.connection_reset().await }),
        )
        .await;
    }

    /// Drop every surface when the plugin fiber unloads.
    pub fn dispose(&self) {
        let surfaces = {
            let mut owned = self.surfaces.lock().expect("feedback surfaces poisoned");
            owned
                .drain()
                .map(|(_, surface)| surface)
                .collect::<Vec<_>>()
        };
        for surface in surfaces {
            surface.dispose();
        }
    }
}

impl From<MessageFeedbackError> for String {
    fn from(value: MessageFeedbackError) -> Self {
        value.message
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::units::u125c::types::{
        MessageFeedbackItem, MessageFeedbackRating, MessageFeedbackVersion, MessageId,
    };

    struct EmptyMessageRemote {
        list_calls: AtomicUsize,
    }

    #[async_trait]
    impl MessageFeedbackRemote for EmptyMessageRemote {
        async fn list(
            &self,
            _: &SessionId,
        ) -> Result<Vec<MessageFeedbackItem>, FeedbackRemoteError> {
            self.list_calls.fetch_add(1, Ordering::SeqCst);
            Ok(Vec::new())
        }

        async fn put(
            &self,
            _: &SessionId,
            message_id: &MessageId,
            rating: MessageFeedbackRating,
            entry: FeedbackRecord,
            _: Option<MessageFeedbackVersion>,
        ) -> Result<MessageFeedbackItem, FeedbackRemoteError> {
            Ok(MessageFeedbackItem {
                message_id: message_id.clone(),
                rating,
                note: entry.text,
                category: entry.category,
                version: "v1".to_owned(),
                created_at: 1,
                updated_at: 1,
            })
        }

        async fn delete(
            &self,
            _: &SessionId,
            _: &MessageId,
            _: MessageFeedbackVersion,
        ) -> Result<(), FeedbackRemoteError> {
            Ok(())
        }
    }

    struct RecordingSessionRemote {
        records: Mutex<Vec<FeedbackRecord>>,
    }

    #[async_trait]
    impl SessionFeedbackRemote for RecordingSessionRemote {
        async fn record(
            &self,
            _: &SessionId,
            entry: FeedbackRecord,
        ) -> Result<(), FeedbackRemoteError> {
            self.records
                .lock()
                .expect("session records poisoned")
                .push(entry);
            Ok(())
        }
    }

    #[dsh_prelude::tokio::test]
    async fn registry_shares_session_surfaces_records_session_feedback_and_resyncs_only_seeded_reads()
     {
        let messages = Arc::new(EmptyMessageRemote {
            list_calls: AtomicUsize::new(0),
        });
        let sessions = Arc::new(RecordingSessionRemote {
            records: Mutex::new(Vec::new()),
        });
        let registry = FeedbackSurfaceRegistry::new(messages.clone(), sessions.clone());

        let surface = registry.surface_for("one");
        assert!(Arc::ptr_eq(&surface, &registry.surface_for("one")));
        registry.open_session("one");
        assert_eq!(
            surface.dialog.snapshot().target,
            Some(FeedbackDialogTarget::Session)
        );
        surface.dialog.edit(None, Some("session note".to_owned()));
        surface.dialog.submit_draft().await;
        assert_eq!(
            sessions.records.lock().expect("records").as_slice(),
            &[FeedbackRecord {
                text: Some("session note".to_owned()),
                category: None
            }]
        );

        registry.connection_reset().await;
        assert_eq!(messages.list_calls.load(Ordering::SeqCst), 0);
        surface.feedback.ensure().await.expect("seed");
        assert_eq!(messages.list_calls.load(Ordering::SeqCst), 1);
        registry.connection_reset().await;
        assert_eq!(messages.list_calls.load(Ordering::SeqCst), 2);
    }
}
