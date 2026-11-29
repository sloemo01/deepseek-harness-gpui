//! Per-message control interaction state ported from `MessageFeedbackActions.tsx`.
//!
//! The renderer owns only the asynchronous verbs; this small machine pins the
//! exact synchronous state transitions around them: one lazy seed per mounted
//! row, pending exclusivity, dialog-vs-retract arbitration, and inline failure
//! copy selection.

use std::sync::{Arc, Mutex as StdMutex};

use super::controller::{MessageFeedbackController, MessageFeedbackRemote};
use super::dialog::{FeedbackDialogController, FeedbackDialogTarget};
use super::types::{
    MessageFeedbackActionResult, MessageFeedbackRating, MessageId, RatingChoice,
    decide_rating_choice,
};

/// Inline failure copy selected by the browser row. Every failure except a
/// compare-and-set conflict uses the generic copy; the stored developer-facing
/// message never reaches the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineFailureCopy {
    Conflict,
    Generic,
}

/// Local state of one mounted pair of rating buttons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageFeedbackControlState {
    /// The first hover/focus starts the Session read; later interactions never
    /// reseed this mounted row, even when that read failed.
    pub seeded: bool,
    /// A click decision or retraction is in flight. Both buttons disable.
    pub pending: bool,
    /// A rejected retraction visible beside the buttons.
    pub failure: Option<InlineFailureCopy>,
}

/// Whether the assistant action strip entry exists at all. This is the share
/// state boundary: a peer without `messageFeedback/put` access renders no
/// controls and performs no read.
pub const fn feedback_controls_visible(access_allowed: bool) -> bool {
    access_allowed
}

/// First-interaction seeding. Returns true exactly once per mounted row.
pub fn seed_on_interaction(state: &mut MessageFeedbackControlState) -> bool {
    if state.seeded {
        return false;
    }
    state.seeded = true;
    true
}

/// Click entry state before the seeding read decides the branch.
pub fn begin_rating_choice(state: &mut MessageFeedbackControlState) {
    state.pending = true;
    state.failure = None;
}

/// Apply the browser branch after `ensure` settles. `OpenDialog` finishes the
/// local pending phase immediately; `Retract` remains pending until the delete
/// settles.
pub fn resolve_rating_choice(
    state: &mut MessageFeedbackControlState,
    seed_ok: bool,
    committed: Option<MessageFeedbackRating>,
    requested: MessageFeedbackRating,
) -> RatingChoice {
    let choice = decide_rating_choice(seed_ok, committed, requested);
    if choice == RatingChoice::OpenDialog {
        state.pending = false;
    }
    choice
}

/// Settle a retraction. Success clears pending without inline copy; failure
/// selects conflict copy only for `version-conflict`.
pub fn finish_retraction(
    state: &mut MessageFeedbackControlState,
    result: &MessageFeedbackActionResult,
) {
    state.pending = false;
    state.failure = match result {
        Ok(()) => None,
        Err(error) if error.code == "version-conflict" => Some(InlineFailureCopy::Conflict),
        Err(_) => Some(InlineFailureCopy::Generic),
    }
}

/// The load failure line is suppressed whenever a more specific retraction
/// failure is already displayed.
pub const fn load_failure_visible(failure: Option<InlineFailureCopy>, load_failed: bool) -> bool {
    failure.is_none() && load_failed
}

struct SharedControl {
    state: MessageFeedbackControlState,
    listeners: Vec<std::sync::Weak<dyn Fn() + Send + Sync>>,
    disposed: bool,
}

/// Mounted-row interaction controller. It owns the same local state React keeps
/// in the row, while reading the committed rating from the Session-wide object
/// layer after the lazy seed rather than trusting the row's rendered snapshot.
pub struct MessageFeedbackActionController<R> {
    feedback: MessageFeedbackController<R>,
    dialog: FeedbackDialogController,
    message_id: MessageId,
    shared: Arc<StdMutex<SharedControl>>,
}

impl<R> Clone for MessageFeedbackActionController<R> {
    fn clone(&self) -> Self {
        Self {
            feedback: self.feedback.clone(),
            dialog: self.dialog.clone(),
            message_id: self.message_id.clone(),
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<R: MessageFeedbackRemote + 'static> MessageFeedbackActionController<R> {
    pub fn new(
        feedback: MessageFeedbackController<R>,
        dialog: FeedbackDialogController,
        message_id: impl Into<MessageId>,
    ) -> Self {
        Self {
            feedback,
            dialog,
            message_id: message_id.into(),
            shared: Arc::new(StdMutex::new(SharedControl {
                state: MessageFeedbackControlState::default(),
                listeners: Vec::new(),
                disposed: false,
            })),
        }
    }

    pub fn snapshot(&self) -> MessageFeedbackControlState {
        self.shared
            .lock()
            .expect("feedback action lock poisoned")
            .state
            .clone()
    }

    pub fn subscribe(&self, listener: Arc<dyn Fn() + Send + Sync>) {
        self.shared
            .lock()
            .expect("feedback action lock poisoned")
            .listeners
            .push(Arc::downgrade(&listener));
    }

    /// First hover/focus seed. The result is intentionally fire-and-forget at
    /// the view edge, exactly like `void ensure()` in the browser row.
    pub async fn seed(&self) {
        let start = self.update_state(|shared| {
            if shared.disposed {
                return false;
            }
            seed_on_interaction(&mut shared.state)
        });
        if start {
            let _ = self.feedback.ensure().await;
        }
    }

    /// Click one rating. A matching committed rating retracts; every other
    /// outcome opens the Session dialog with the requested judgment.
    pub async fn choose(&self, rating: MessageFeedbackRating) {
        if self.disposed() {
            return;
        }
        self.update_state(|shared| {
            begin_rating_choice(&mut shared.state);
            true
        });
        let loaded = self.feedback.ensure().await;
        if self.disposed() {
            return;
        }
        let committed = self
            .feedback
            .snapshot()
            .items
            .get(&self.message_id)
            .map(|item| item.rating);
        let choice = self.update_state(|shared| {
            resolve_rating_choice(&mut shared.state, loaded.is_ok(), committed, rating)
        });
        match choice {
            RatingChoice::OpenDialog => {
                self.dialog.open(FeedbackDialogTarget::Message {
                    message_id: self.message_id.clone(),
                    rating,
                });
            }
            RatingChoice::Retract => {
                let result = self.feedback.retract(&self.message_id, rating).await;
                if self.disposed() {
                    return;
                }
                self.update_state(|shared| {
                    finish_retraction(&mut shared.state, &result);
                    true
                });
            }
        }
    }

    /// Row unmount: late seed/retraction settlement publishes nothing locally.
    pub fn dispose(&self) {
        let mut shared = self.shared.lock().expect("feedback action lock poisoned");
        shared.disposed = true;
        shared.listeners.clear();
    }

    fn disposed(&self) -> bool {
        self.shared
            .lock()
            .expect("feedback action lock poisoned")
            .disposed
    }

    fn update_state<T>(&self, update: impl FnOnce(&mut SharedControl) -> T) -> T {
        let (result, listeners) = {
            let mut shared = self.shared.lock().expect("feedback action lock poisoned");
            let result = update(&mut shared);
            shared
                .listeners
                .retain(|listener| listener.upgrade().is_some());
            (result, shared.listeners.clone())
        };
        for weak in listeners {
            if let Some(listener) = weak.upgrade()
                && std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| listener())).is_err()
            {
                eprintln!("[ui-message-feedback] subscriber threw");
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u125c::types::MessageFeedbackError;

    #[test]
    fn row_is_absent_without_message_feedback_put_access() {
        assert!(!feedback_controls_visible(false));
        assert!(feedback_controls_visible(true));
    }

    #[test]
    fn seeding_happens_once_per_mounted_row_even_after_failure() {
        let mut state = MessageFeedbackControlState::default();
        assert!(seed_on_interaction(&mut state));
        assert!(!seed_on_interaction(&mut state));
        assert!(!seed_on_interaction(&mut state));
    }

    #[test]
    fn dialog_branch_finishes_pending_and_retract_stays_pending_until_delete_settles() {
        let mut state = MessageFeedbackControlState {
            failure: Some(InlineFailureCopy::Generic),
            ..Default::default()
        };
        begin_rating_choice(&mut state);
        assert!(state.pending);
        assert_eq!(state.failure, None);
        assert_eq!(
            resolve_rating_choice(&mut state, true, None, MessageFeedbackRating::Positive),
            RatingChoice::OpenDialog
        );
        assert!(!state.pending);

        begin_rating_choice(&mut state);
        assert_eq!(
            resolve_rating_choice(
                &mut state,
                true,
                Some(MessageFeedbackRating::Positive),
                MessageFeedbackRating::Positive,
            ),
            RatingChoice::Retract
        );
        assert!(state.pending);
        finish_retraction(&mut state, &Ok(()));
        assert!(!state.pending);
        assert_eq!(state.failure, None);
    }

    #[test]
    fn retraction_failure_copy_is_conflict_only_for_version_conflict() {
        let mut state = MessageFeedbackControlState::default();
        finish_retraction(
            &mut state,
            &Err(MessageFeedbackError::new(
                "version-conflict",
                "feedback changed elsewhere",
            )),
        );
        assert_eq!(state.failure, Some(InlineFailureCopy::Conflict));
        finish_retraction(
            &mut state,
            &Err(MessageFeedbackError::new("target-not-found", "missing")),
        );
        assert_eq!(state.failure, Some(InlineFailureCopy::Generic));
    }

    #[test]
    fn inline_retraction_failure_suppresses_the_load_failure_line() {
        assert!(load_failure_visible(None, true));
        assert!(!load_failure_visible(
            Some(InlineFailureCopy::Generic),
            true
        ));
        assert!(!load_failure_visible(None, false));
    }

    use std::sync::Mutex;

    use crate::units::u125c::dialog::FeedbackSubmit;
    use crate::units::u125c::types::{
        FeedbackRecord, FeedbackRemoteError, MessageFeedbackItem, MessageFeedbackVersion, SessionId,
    };
    use dsh_prelude::async_trait;

    struct MemoryRemote {
        items: Mutex<std::collections::HashMap<MessageId, MessageFeedbackItem>>,
        fail_list: bool,
    }

    impl MemoryRemote {
        fn new(items: Vec<MessageFeedbackItem>) -> Self {
            Self {
                items: Mutex::new(
                    items
                        .into_iter()
                        .map(|item| (item.message_id.clone(), item))
                        .collect(),
                ),
                fail_list: false,
            }
        }
    }

    #[async_trait]
    impl MessageFeedbackRemote for MemoryRemote {
        async fn list(
            &self,
            _: &SessionId,
        ) -> Result<Vec<MessageFeedbackItem>, FeedbackRemoteError> {
            if self.fail_list {
                return Err(FeedbackRemoteError::carrier("offline", "offline"));
            }
            Ok(self
                .items
                .lock()
                .expect("memory remote poisoned")
                .values()
                .cloned()
                .collect())
        }

        async fn put(
            &self,
            _: &SessionId,
            message_id: &MessageId,
            rating: MessageFeedbackRating,
            entry: FeedbackRecord,
            _: Option<MessageFeedbackVersion>,
        ) -> Result<MessageFeedbackItem, FeedbackRemoteError> {
            let item = MessageFeedbackItem {
                message_id: message_id.clone(),
                rating,
                note: entry.text,
                category: entry.category,
                version: "v1".to_owned(),
                created_at: 1,
                updated_at: 1,
            };
            self.items
                .lock()
                .expect("memory remote poisoned")
                .insert(message_id.clone(), item.clone());
            Ok(item)
        }

        async fn delete(
            &self,
            _: &SessionId,
            message_id: &MessageId,
            _: MessageFeedbackVersion,
        ) -> Result<(), FeedbackRemoteError> {
            self.items
                .lock()
                .expect("memory remote poisoned")
                .remove(message_id);
            Ok(())
        }
    }

    struct NoopSubmit;

    #[async_trait]
    impl FeedbackSubmit for NoopSubmit {
        async fn submit(
            &self,
            _: FeedbackDialogTarget,
            _: FeedbackRecord,
        ) -> MessageFeedbackActionResult {
            Ok(())
        }
    }

    fn action_fixture(
        items: Vec<MessageFeedbackItem>,
    ) -> (
        MessageFeedbackActionController<MemoryRemote>,
        FeedbackDialogController,
    ) {
        let feedback =
            MessageFeedbackController::new(Arc::new(MemoryRemote::new(items)), "session");
        let dialog = FeedbackDialogController::new(Arc::new(NoopSubmit));
        let action = MessageFeedbackActionController::new(feedback, dialog.clone(), "message");
        (action, dialog)
    }

    fn item(rating: MessageFeedbackRating) -> MessageFeedbackItem {
        MessageFeedbackItem {
            message_id: "message".to_owned(),
            rating,
            note: None,
            category: None,
            version: "v1".to_owned(),
            created_at: 1,
            updated_at: 1,
        }
    }

    #[dsh_prelude::tokio::test]
    async fn choosing_an_uncommitted_rating_opens_the_shared_dialog() {
        let (action, dialog) = action_fixture(Vec::new());
        action.choose(MessageFeedbackRating::Positive).await;
        assert!(!action.snapshot().pending);
        assert_eq!(
            dialog.snapshot().target,
            Some(FeedbackDialogTarget::Message {
                message_id: "message".to_owned(),
                rating: MessageFeedbackRating::Positive,
            })
        );
    }

    #[dsh_prelude::tokio::test]
    async fn choosing_the_committed_rating_retracts_it_after_the_delete_settles() {
        let (action, dialog) = action_fixture(vec![item(MessageFeedbackRating::Positive)]);
        action.choose(MessageFeedbackRating::Positive).await;
        assert!(!action.snapshot().pending);
        assert_eq!(action.snapshot().failure, None);
        assert_eq!(dialog.snapshot().target, None);
    }

    #[dsh_prelude::tokio::test]
    async fn a_failed_seed_still_routes_the_click_to_the_dialog() {
        let mut remote = MemoryRemote::new(Vec::new());
        remote.fail_list = true;
        let feedback = MessageFeedbackController::new(Arc::new(remote), "session");
        let dialog = FeedbackDialogController::new(Arc::new(NoopSubmit));
        let action = MessageFeedbackActionController::new(feedback, dialog.clone(), "message");
        action.choose(MessageFeedbackRating::Negative).await;
        assert!(!action.snapshot().pending);
        assert_eq!(
            dialog.snapshot().target,
            Some(FeedbackDialogTarget::Message {
                message_id: "message".to_owned(),
                rating: MessageFeedbackRating::Negative,
            })
        );
    }
}
