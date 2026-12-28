//! Readonly same-process approval question value.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use dsh_core::ids::ToolCallId;
use dsh_core_tools::units::u022b::ToolSignal;
use dsh_prelude::futures::future::BoxFuture;
use tokio_util::sync::CancellationToken;

use super::facades::ApprovalAgent;
use super::types::DisplayReason;

/// Cancellation surface of one pending approval question, equivalent to the
/// oracle's borrowed `AbortSignal`.
pub trait ApprovalSignal: Send + Sync {
    /// Whether cancellation is already observable.
    fn aborted(&self) -> bool;

    /// Complete when cancellation becomes observable. Implementations must
    /// return immediately for an already-cancelled signal.
    fn wait<'a>(&'a self) -> BoxFuture<'a, ()>;
}

impl ApprovalSignal for CancellationToken {
    fn aborted(&self) -> bool {
        self.is_cancelled()
    }

    fn wait<'a>(&'a self) -> BoxFuture<'a, ()> {
        Box::pin(self.cancelled())
    }
}

impl ApprovalSignal for ToolSignal {
    fn aborted(&self) -> bool {
        ToolSignal::aborted(self)
    }

    fn wait<'a>(&'a self) -> BoxFuture<'a, ()> {
        Box::pin(ToolSignal::wait(self))
    }
}

/// Readonly same-process permission question. `call_id` links to an already
/// presented tool call, so arguments are not duplicated here.
///
/// The value is cheap to clone for the native listener chain; clones share the
/// exact agent handle and cancellation token, matching the borrowed readonly
/// request object of the TypeScript oracle.
#[derive(Clone)]
pub struct ApprovalRequest {
    agent: Arc<dyn ApprovalAgent>,
    tool_name: String,
    call_id: Option<ToolCallId>,
    reason: Option<String>,
    display_reason: Option<DisplayReason>,
    signal: Option<Arc<dyn ApprovalSignal>>,
    answered_by: Arc<Mutex<Option<String>>>,
    /// Present when the asker offers it; true once a person took the offer.
    for_session: Option<Arc<AtomicBool>>,
}

impl ApprovalRequest {
    pub fn new(agent: Arc<dyn ApprovalAgent>, tool_name: impl Into<String>) -> Self {
        Self {
            agent,
            tool_name: tool_name.into(),
            call_id: None,
            reason: None,
            display_reason: None,
            signal: None,
            answered_by: Arc::default(),
            for_session: None,
        }
    }

    pub fn with_call_id(mut self, call_id: ToolCallId) -> Self {
        self.call_id = Some(call_id);
        self
    }

    pub fn with_reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    pub fn with_display_reason(mut self, reason: DisplayReason) -> Self {
        self.display_reason = Some(reason);
        self
    }

    pub fn with_signal(mut self, signal: impl ApprovalSignal + 'static) -> Self {
        self.signal = Some(Arc::new(signal));
        self
    }

    /// Attach one already shared signal without wrapping it in a second allocation.
    pub fn with_shared_signal(mut self, signal: Arc<dyn ApprovalSignal>) -> Self {
        self.signal = Some(signal);
        self
    }

    /// Also offers a person to allow the session's further calls of this kind.
    /// The outcome is `allowed-once` either way; the asker applies the rest when
    /// [`Self::allowed_for_session`] says so on a clone it kept.
    pub fn offering_session(mut self) -> Self {
        self.for_session = Some(Arc::default());
        self
    }

    pub fn offers_session(&self) -> bool {
        self.for_session.is_some()
    }

    pub fn allowed_for_session(&self) -> bool {
        let taken = self.for_session.as_ref();
        taken.is_some_and(|taken| taken.load(Ordering::SeqCst))
    }

    /// Takes the offer. Returns false when there is none.
    pub(super) fn allow_for_session(&self) -> bool {
        let Some(taken) = &self.for_session else {
            return false;
        };
        taken.store(true, Ordering::SeqCst);
        true
    }

    /// The agent on whose behalf the question is asked.
    pub fn agent(&self) -> &Arc<dyn ApprovalAgent> {
        &self.agent
    }

    /// The tool the question is about (presentation and audit).
    pub fn tool_name(&self) -> &str {
        &self.tool_name
    }

    /// The exact tool call being decided, when the asker has one.
    pub fn call_id(&self) -> Option<&ToolCallId> {
        self.call_id.as_ref()
    }

    /// The asker's human-readable explanation of why it is asking.
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    /// Localized presentation only; never persisted in approval audit events.
    pub fn display_reason(&self) -> Option<&DisplayReason> {
        self.display_reason.as_ref()
    }

    /// Name the plugin whose answer this is. The outermost listener that
    /// decides runs last, so its name stays.
    pub fn answered_by(&self, plugin: &str) {
        *self.answered_by.lock().unwrap_or_else(PoisonError::into_inner) = Some(plugin.to_owned());
    }

    pub(super) fn take_answered_by(&self) -> Option<String> {
        self.answered_by.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// Cancellation lifetime of the pending request.
    pub fn signal(&self) -> Option<&Arc<dyn ApprovalSignal>> {
        self.signal.as_ref()
    }
}

/// Client-safe payload shape declared for the approval answerer waterfall.
///
/// In the TypeScript type system this is a separate interface that
/// `ApprovalRequest` extends while repeating the same readonly fields; at
/// runtime the service passes one borrowed object. The Rust value above is
/// already the same immutable runtime shape, so the event contract is an alias.
pub type ApprovalRequestEvent = ApprovalRequest;
