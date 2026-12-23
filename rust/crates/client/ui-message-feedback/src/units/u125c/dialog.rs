use std::sync::{Arc, Mutex};

use dsh_prelude::async_trait;

use super::types::{
    FeedbackCategory, FeedbackRecord, MessageFeedbackActionResult, MessageFeedbackRating, MessageId,
};

/// What one open dialog submits to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedbackDialogTarget {
    Session,
    Message {
        message_id: MessageId,
        rating: MessageFeedbackRating,
    },
}

/// Dialog and toast state rendered by the overlay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedbackDialogState {
    pub target: Option<FeedbackDialogTarget>,
    pub category: Option<FeedbackCategory>,
    pub text: String,
    /// Submission in flight; form ignores edits and submits until settled.
    pub submitting: bool,
    /// Failure code of the last submission from this open.
    pub failure: Option<String>,
    /// Sequence of acknowledgement toast on screen; zero while none.
    pub toast: u64,
}

impl Default for FeedbackDialogState {
    fn default() -> Self {
        Self {
            target: None,
            category: None,
            text: String::new(),
            submitting: false,
            failure: None,
            toast: 0,
        }
    }
}

/// Record one submission against its target.
#[async_trait]
pub trait FeedbackSubmit: Send + Sync {
    async fn submit(
        &self,
        target: FeedbackDialogTarget,
        entry: FeedbackRecord,
    ) -> MessageFeedbackActionResult;
}

struct Shared {
    state: FeedbackDialogState,
    generation: u64,
    toast_seq: u64,
    listeners: Vec<std::sync::Weak<dyn Fn() + Send + Sync>>,
}

/// Per-session dialog controller; one instance backs overlay and message controls.
/// Cloning shares the same per-session state, like the browser controller
/// object handed to both slot entries.
#[derive(Clone)]
pub struct FeedbackDialogController {
    submit: Arc<dyn FeedbackSubmit>,
    shared: Arc<Mutex<Shared>>,
}

impl FeedbackDialogController {
    pub fn new(submit: Arc<dyn FeedbackSubmit>) -> Self {
        Self {
            submit,
            shared: Arc::new(Mutex::new(Shared {
                state: FeedbackDialogState::default(),
                generation: 0,
                toast_seq: 0,
                listeners: Vec::new(),
            })),
        }
    }

    pub fn snapshot(&self) -> FeedbackDialogState {
        self.shared
            .lock()
            .expect("feedback dialog lock poisoned")
            .state
            .clone()
    }

    pub fn subscribe(&self, listener: Arc<dyn Fn() + Send + Sync>) -> impl FnOnce() {
        let weak = Arc::downgrade(&listener);
        self.shared
            .lock()
            .expect("feedback dialog lock poisoned")
            .listeners
            .push(weak.clone());
        let shared = Arc::clone(&self.shared);
        move || {
            shared
                .lock()
                .expect("feedback dialog lock poisoned")
                .listeners
                .retain(|candidate| match (candidate.upgrade(), weak.upgrade()) {
                    (Some(candidate), Some(target)) => !Arc::ptr_eq(&candidate, &target),
                    _ => false,
                });
        }
    }

    /// Open with an empty draft, replacing any open draft.
    pub fn open(&self, target: FeedbackDialogTarget) {
        self.update(|shared| {
            shared.generation += 1;
            let toast = shared.state.toast;
            shared.state = FeedbackDialogState {
                target: Some(target),
                toast,
                ..FeedbackDialogState::default()
            };
        });
    }

    /// Close and discard the draft; an existing toast stays visible.
    pub fn dismiss(&self) {
        self.update(|shared| {
            shared.generation += 1;
            let toast = shared.state.toast;
            shared.state = FeedbackDialogState {
                toast,
                ..FeedbackDialogState::default()
            };
        });
    }

    /// Replace part of the draft while editable.
    pub fn edit(&self, category: Option<Option<FeedbackCategory>>, text: Option<String>) {
        self.update(|shared| {
            if shared.state.target.is_none() || shared.state.submitting {
                return;
            }
            if let Some(category) = category {
                shared.state.category = category;
            }
            if let Some(text) = text {
                shared.state.text = text;
            }
        });
    }

    /// Submit the draft. Success closes only the originating draft but always
    /// raises a toast; failure keeps the same draft open and publishes its code.
    pub async fn submit_draft(&self) {
        let (target, entry, generation) = {
            let mut shared = self.shared.lock().expect("feedback dialog lock poisoned");
            let Some(target) = shared.state.target.clone() else {
                return;
            };
            if shared.state.submitting {
                return;
            }
            let generation = shared.generation;
            shared.state.submitting = true;
            shared.state.failure = None;
            let text = shared.state.text.trim().to_owned();
            let entry = FeedbackRecord {
                text: (!text.is_empty()).then_some(text),
                category: shared.state.category,
            };
            drop(shared);
            self.notify();
            (target, entry, generation)
        };
        let result = self.submit.submit(target, entry).await;
        if result.is_ok() {
            let current_generation = self
                .shared
                .lock()
                .expect("feedback dialog lock poisoned")
                .generation;
            if generation == current_generation {
                self.dismiss();
            }
            self.acknowledge();
            return;
        }
        let code = result.err().map(|error| error.code);
        self.update(|shared| {
            if generation != shared.generation {
                return;
            }
            shared.state.submitting = false;
            shared.state.failure = code;
            shared.state.toast = 0;
        });
    }

    /// Clear the failure toast without closing its draft.
    pub fn dismiss_failure(&self) {
        self.update(|shared| shared.state.failure = None);
    }

    /// Show/restart the acknowledgement toast.
    fn acknowledge(&self) {
        self.update(|shared| {
            shared.toast_seq += 1;
            shared.state.toast = shared.toast_seq;
        });
    }

    /// Retire one toast after its fade; newer toasts are left alone.
    pub fn dismiss_toast(&self, sequence: u64) {
        self.update(|shared| {
            if shared.state.toast == sequence {
                shared.state.toast = 0;
            }
        });
    }

    /// Scope teardown: drop draft and toast and orphan in-flight work.
    pub fn dispose(&self) {
        self.update(|shared| {
            shared.generation += 1;
            shared.state = FeedbackDialogState::default();
        });
    }

    fn update(&self, update: impl FnOnce(&mut Shared)) {
        {
            let mut shared = self.shared.lock().expect("feedback dialog lock poisoned");
            update(&mut shared);
        }
        self.notify();
    }

    fn notify(&self) {
        let listeners = {
            let mut shared = self.shared.lock().expect("feedback dialog lock poisoned");
            shared
                .listeners
                .retain(|listener| listener.upgrade().is_some());
            shared.listeners.clone()
        };
        for listener in listeners
            .into_iter()
            .filter_map(|listener| listener.upgrade())
        {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| listener())).is_err() {
                eprintln!("[ui-message-feedback] subscriber threw");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    struct RecordingSubmit {
        calls: StdMutex<Vec<(FeedbackDialogTarget, FeedbackRecord)>>,
        result: MessageFeedbackActionResult,
    }

    impl RecordingSubmit {
        fn new(result: MessageFeedbackActionResult) -> Self {
            Self {
                calls: StdMutex::new(Vec::new()),
                result,
            }
        }
    }

    #[async_trait]
    impl FeedbackSubmit for RecordingSubmit {
        async fn submit(
            &self,
            target: FeedbackDialogTarget,
            entry: FeedbackRecord,
        ) -> MessageFeedbackActionResult {
            self.calls
                .lock()
                .expect("submit calls poisoned")
                .push((target, entry));
            self.result.clone()
        }
    }

    fn message_target() -> FeedbackDialogTarget {
        FeedbackDialogTarget::Message {
            message_id: "m-1".to_owned(),
            rating: MessageFeedbackRating::Positive,
        }
    }

    #[dsh_prelude::tokio::test]
    async fn submits_trimmed_text_and_category_then_closes_with_toast() {
        let submit = Arc::new(RecordingSubmit::new(Ok(())));
        let controller = FeedbackDialogController::new(submit.clone());
        controller.open(FeedbackDialogTarget::Session);
        controller.edit(Some(Some(FeedbackCategory::ServiceStability)), None);
        controller.edit(None, Some("  timed out twice  ".to_owned()));

        controller.submit_draft().await;

        assert_eq!(
            submit.calls.lock().expect("calls").as_slice(),
            &[(
                FeedbackDialogTarget::Session,
                FeedbackRecord {
                    text: Some("timed out twice".to_owned()),
                    category: Some(FeedbackCategory::ServiceStability),
                },
            )]
        );
        let state = controller.snapshot();
        assert_eq!(state.target, None);
        assert_eq!(state.toast, 1);
    }

    #[dsh_prelude::tokio::test]
    async fn whitespace_only_text_is_omitted_from_the_entry() {
        let submit = Arc::new(RecordingSubmit::new(Ok(())));
        let controller = FeedbackDialogController::new(submit.clone());
        controller.open(FeedbackDialogTarget::Session);
        controller.edit(None, Some("   ".to_owned()));

        controller.submit_draft().await;

        assert_eq!(
            submit.calls.lock().expect("calls").as_slice(),
            &[(FeedbackDialogTarget::Session, FeedbackRecord::default())]
        );
    }

    #[dsh_prelude::tokio::test]
    async fn failure_keeps_the_same_draft_open_and_failure_dismissal_preserves_it() {
        let submit = Arc::new(RecordingSubmit::new(Err(
            super::super::types::MessageFeedbackError::new("version-conflict", "changed"),
        )));
        let controller = FeedbackDialogController::new(submit);
        let target = message_target();
        controller.open(target.clone());
        controller.edit(None, Some("draft".to_owned()));

        controller.submit_draft().await;

        let state = controller.snapshot();
        assert_eq!(state.target, Some(target.clone()));
        assert_eq!(state.text, "draft");
        assert!(!state.submitting);
        assert_eq!(state.failure.as_deref(), Some("version-conflict"));
        assert_eq!(state.toast, 0);
        controller.dismiss_failure();
        let state = controller.snapshot();
        assert_eq!(state.failure, None);
        assert_eq!(state.target, Some(target));
    }

    #[dsh_prelude::tokio::test]
    async fn toast_retirement_only_accepts_the_displayed_sequence() {
        let submit = Arc::new(RecordingSubmit::new(Ok(())));
        let controller = FeedbackDialogController::new(submit);
        controller.open(FeedbackDialogTarget::Session);
        controller.submit_draft().await;
        controller.open(FeedbackDialogTarget::Session);
        controller.submit_draft().await;
        assert_eq!(controller.snapshot().toast, 2);

        controller.dismiss_toast(1);
        assert_eq!(controller.snapshot().toast, 2);
        controller.dismiss_toast(2);
        assert_eq!(controller.snapshot().toast, 0);
    }
}
