//! Migration unit `u124a` for `packages/client/ui-approval`.
//!
//! Native approval interaction and GPUI presentation. The unit implements the
//! one-shot pending-decision lifecycle, delegation sentinel, answer locking,
//! Enter/Escape keyboard semantics, warning presentation, exact localized
//! dictionaries, and the visual structure/metrics of the browser approval card.

pub mod card;
pub mod locales;
pub mod panel;
pub mod pending;
pub mod warning;

pub use card::{
    ApprovalAction, ApprovalCardController, ApprovalCardGeometry, ApprovalCardInput,
    ApprovalCompositionState, ApprovalDecisionRequest, ApprovalSubject, ApprovalWarningCopy,
    approval_card, approval_card_with_geometry,
};
pub use locales::{ApprovalCopy, ApprovalKey, copy_for_locale};
pub use panel::{ApprovalPanelProjection, approval_panel_projection, resolve_localized_reason};
pub use pending::{
    ApprovalAbortRegistration, ApprovalAbortSignal, ApprovalDecision, ApprovalPresentationRequest,
    PendingApproval, PendingApprovalError, PendingApprovalResult,
};
pub use warning::{
    ApprovalWarningController, WARNING_POINTER_GRACE_MS, WarningEscapeEffect, WarningEscapeEvent,
    WarningPointerType,
};
