use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use dsh_prelude::futures::channel::oneshot;

#[derive(Default)]
struct AbortState {
    aborted: Option<String>,
    next_id: u64,
    listeners: HashMap<u64, Rc<dyn Fn(String)>>,
}

/// Native delivery-lifetime signal equivalent to the browser `AbortSignal`
/// carried by an approval request. Listeners registered after abortion fire
/// immediately, and unregistering before settlement is exact.
#[derive(Clone, Default)]
pub struct ApprovalAbortSignal {
    state: Rc<RefCell<AbortState>>,
}

impl ApprovalAbortSignal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn aborted(reason: impl Into<String>) -> Self {
        let signal = Self::new();
        signal.abort(reason);
        signal
    }

    pub fn is_aborted(&self) -> bool {
        self.state.borrow().aborted.is_some()
    }

    pub fn abort(&self, reason: impl Into<String>) {
        let (reason, listeners) = {
            let mut state = self.state.borrow_mut();
            if state.aborted.is_some() {
                return;
            }
            let reason = reason.into();
            state.aborted = Some(reason.clone());
            (reason, std::mem::take(&mut state.listeners))
        };
        for (_, listener) in listeners {
            listener(reason.clone());
        }
    }

    pub fn on_abort(&self, listener: impl Fn(String) + 'static) -> ApprovalAbortRegistration {
        let listener = Rc::new(listener);
        let (id, immediate) = {
            let mut state = self.state.borrow_mut();
            if let Some(reason) = &state.aborted {
                (0, Some(reason.clone()))
            } else {
                state.next_id += 1;
                let id = state.next_id;
                state.listeners.insert(id, listener.clone());
                (id, None)
            }
        };
        if let Some(reason) = immediate {
            listener(reason);
        }
        ApprovalAbortRegistration {
            signal: self.clone(),
            id,
        }
    }

    fn unregister(&self, id: u64) {
        if id != 0 {
            self.state.borrow_mut().listeners.remove(&id);
        }
    }
}

/// RAII unregistration mirroring `removeEventListener` at settlement.
pub struct ApprovalAbortRegistration {
    signal: ApprovalAbortSignal,
    id: u64,
}

impl Drop for ApprovalAbortRegistration {
    fn drop(&mut self) {
        self.signal.unregister(self.id);
    }
}

/// Decisions this interactive client presentation supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalDecision {
    AllowedOnce,
    Rejected,
}

impl ApprovalDecision {
    /// Exact wire string returned to the Host approval waterfall.
    pub const fn wire_value(self) -> &'static str {
        match self {
            Self::AllowedOnce => "allowed-once",
            Self::Rejected => "rejected",
        }
    }
}

/// Requester-owned localized presentation text with an English fallback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalizedReason {
    pub fallback: String,
    pub localized: HashMap<String, String>,
}

/// Host approval request projected through the remote event boundary.
#[derive(Clone, Default)]
pub struct ApprovalPresentationRequest {
    pub tool_name: String,
    pub call_id: Option<String>,
    pub reason: Option<String>,
    pub display_reason: Option<LocalizedReason>,
    /// Delivery lifetime of the forwarded Host request. Abortion settles the
    /// pending presentation exactly once with `Aborted`.
    pub signal: Option<ApprovalAbortSignal>,
}

/// Terminal non-decision outcomes of a pending approval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingApprovalError {
    /// Instance-private waterfall delegation sentinel. The token prevents one
    /// pending request from recognizing another request's sentinel as its own.
    Delegated {
        token: u64,
    },
    Aborted(String),
    AlreadySettled(String),
}

impl std::fmt::Display for PendingApprovalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Delegated { .. } => write!(f, "pending approval delegated"),
            Self::Aborted(reason) => write!(f, "approval request was aborted: {reason}"),
            Self::AlreadySettled(key) => write!(f, "pending approval {key} is already settled"),
        }
    }
}

impl std::error::Error for PendingApprovalError {}

pub type PendingApprovalResult = Result<ApprovalDecision, PendingApprovalError>;

static NEXT_APPROVAL_KEY: AtomicU64 = AtomicU64::new(0);
static NEXT_DELEGATION_TOKEN: AtomicU64 = AtomicU64::new(0);

enum Settlement {
    Pending(oneshot::Sender<PendingApprovalResult>),
    Settled,
}

/// One answerable client presentation of a pending host waterfall. Instances
/// are single-threaded UI objects and intentionally use `Rc`/`RefCell`.
pub struct PendingApproval {
    pub kind: &'static str,
    /// Opaque render identity and one-shot remount axis.
    pub key: String,
    pub tool_name: String,
    pub session_id: String,
    pub call_id: Option<String>,
    pub reason: Option<String>,
    pub display_reason: Option<LocalizedReason>,
    settlement: Rc<RefCell<Settlement>>,
    abort_registration: Rc<RefCell<Option<ApprovalAbortRegistration>>>,
    delegation_token: u64,
}

impl PendingApproval {
    /// Construct a pending presentation and its host-waterfall result receiver.
    pub fn new(
        session_id: impl Into<String>,
        request: ApprovalPresentationRequest,
    ) -> (Self, oneshot::Receiver<PendingApprovalResult>) {
        let sequence = NEXT_APPROVAL_KEY.fetch_add(1, Ordering::Relaxed) + 1;
        let delegation_token = NEXT_DELEGATION_TOKEN.fetch_add(1, Ordering::Relaxed) + 1;
        let (sender, receiver) = oneshot::channel();
        let settlement = Rc::new(RefCell::new(Settlement::Pending(sender)));
        let abort_registration = Rc::new(RefCell::new(None));
        if let Some(signal) = request.signal {
            let abort_settlement = Rc::clone(&settlement);
            let registration = signal.on_abort(move |reason| {
                settle_shared(
                    &abort_settlement,
                    Err(PendingApprovalError::Aborted(reason)),
                );
            });
            *abort_registration.borrow_mut() = Some(registration);
        }
        (
            Self {
                kind: "approval",
                key: format!("approval:{sequence}"),
                tool_name: request.tool_name,
                session_id: session_id.into(),
                call_id: request.call_id,
                reason: request.reason,
                display_reason: request.display_reason,
                settlement,
                abort_registration,
                delegation_token,
            },
            receiver,
        )
    }

    /// Availability after answer or withdrawal.
    pub fn answerable(&self) -> bool {
        matches!(&*self.settlement.borrow(), Settlement::Pending(_))
    }

    /// Resolve the host waterfall with the user's decision.
    pub fn answer(&self, outcome: ApprovalDecision) -> Result<(), PendingApprovalError> {
        self.finish(Ok(outcome))
    }

    /// Delegate an unanswered request to the next waterfall listener.
    pub fn delegate(&self) {
        if !self.answerable() {
            return;
        }
        let _ = self.finish(Err(PendingApprovalError::Delegated {
            token: self.delegation_token,
        }));
    }

    /// End an unanswered presentation when transport, scope, or plugin lifetime ends.
    pub fn abort(&self, reason: impl Into<String>) {
        if !self.answerable() {
            return;
        }
        let _ = self.finish(Err(PendingApprovalError::Aborted(reason.into())));
    }

    /// Whether this rejection is this instance's private delegation sentinel.
    pub fn is_delegation(&self, error: &PendingApprovalError) -> bool {
        matches!(
            error,
            PendingApprovalError::Delegated { token } if *token == self.delegation_token
        )
    }

    fn finish(&self, result: PendingApprovalResult) -> Result<(), PendingApprovalError> {
        // The browser contract removes the abort listener before publishing
        // settlement. Dropping the registration is therefore part of `finish`,
        // not merely object teardown.
        drop(self.abort_registration.borrow_mut().take());
        if !settle_shared(&self.settlement, result) {
            return Err(PendingApprovalError::AlreadySettled(self.key.clone()));
        }
        Ok(())
    }
}

fn settle_shared(settlement: &Rc<RefCell<Settlement>>, result: PendingApprovalResult) -> bool {
    let sender = {
        let mut settlement = settlement.borrow_mut();
        match std::mem::replace(&mut *settlement, Settlement::Settled) {
            Settlement::Pending(sender) => sender,
            Settlement::Settled => return false,
        }
    };
    // If the waterfall owner disappeared, the user-visible settlement still
    // remains final; send failure is intentionally not a second settlement.
    let _ = sender.send(result);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_settles_once() {
        let (pending, result) = PendingApproval::new(
            "s",
            ApprovalPresentationRequest {
                tool_name: "shell".into(),
                ..Default::default()
            },
        );
        assert!(pending.answerable());
        pending
            .answer(ApprovalDecision::AllowedOnce)
            .expect("first answer");
        assert!(!pending.answerable());
        assert!(matches!(
            pending.answer(ApprovalDecision::Rejected),
            Err(PendingApprovalError::AlreadySettled(_))
        ));
        let outcome = result.now_or_never().expect("settled").expect("sent");
        assert_eq!(outcome, Ok(ApprovalDecision::AllowedOnce));
    }

    #[test]
    fn delegation_is_distinct() {
        let (pending, result) = PendingApproval::new("s", ApprovalPresentationRequest::default());
        pending.delegate();
        let outcome = result.now_or_never().expect("settled").expect("sent");
        let error = outcome.expect_err("delegation");
        assert!(matches!(error, PendingApprovalError::Delegated { .. }));
        assert!(pending.is_delegation(&error));

        let (other, _) = PendingApproval::new("s", ApprovalPresentationRequest::default());
        assert!(!other.is_delegation(&error));
        other.abort("cleanup");
    }

    #[test]
    fn decisions_have_exact_wire_values() {
        assert_eq!(ApprovalDecision::AllowedOnce.wire_value(), "allowed-once");
        assert_eq!(ApprovalDecision::Rejected.wire_value(), "rejected");
    }

    #[test]
    fn already_aborted_signal_settles_immediately() {
        let signal = ApprovalAbortSignal::aborted("transport closed");
        let (pending, result) = PendingApproval::new(
            "s",
            ApprovalPresentationRequest {
                signal: Some(signal),
                ..Default::default()
            },
        );
        assert!(!pending.answerable());
        let outcome = result.now_or_never().expect("settled").expect("sent");
        assert_eq!(
            outcome,
            Err(PendingApprovalError::Aborted("transport closed".into()))
        );
    }

    #[test]
    fn late_signal_abort_is_exactly_once() {
        let signal = ApprovalAbortSignal::new();
        let (pending, result) = PendingApproval::new(
            "s",
            ApprovalPresentationRequest {
                signal: Some(signal.clone()),
                ..Default::default()
            },
        );
        assert!(pending.answerable());
        signal.abort("scope ended");
        signal.abort("ignored second reason");
        assert!(!pending.answerable());
        assert!(matches!(
            pending.answer(ApprovalDecision::AllowedOnce),
            Err(PendingApprovalError::AlreadySettled(_))
        ));
        let outcome = result.now_or_never().expect("settled").expect("sent");
        assert_eq!(
            outcome,
            Err(PendingApprovalError::Aborted("scope ended".into()))
        );
    }

    #[test]
    fn answer_unregisters_the_delivery_listener_before_settlement() {
        let signal = ApprovalAbortSignal::new();
        let (pending, result) = PendingApproval::new(
            "s",
            ApprovalPresentationRequest {
                signal: Some(signal.clone()),
                ..Default::default()
            },
        );
        pending
            .answer(ApprovalDecision::Rejected)
            .expect("first answer");
        signal.abort("late cancellation");
        let outcome = result.now_or_never().expect("settled").expect("sent");
        assert_eq!(outcome, Ok(ApprovalDecision::Rejected));
    }

    use dsh_prelude::futures::FutureExt;
}
