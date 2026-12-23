//! Migration unit `u124a` for `packages/client/ui-approval`.
//!
//! Native approval interaction and GPUI presentation. The unit implements the
//! one-shot pending-decision lifecycle, delegation sentinel, answer locking,
//! Enter/Escape keyboard semantics, warning presentation, exact localized
//! dictionaries, and the visual structure/metrics of the browser approval card.

#[cfg(not(target_arch = "wasm32"))]
pub mod card;
pub mod locales;
#[cfg(not(target_arch = "wasm32"))]
pub mod panel;
#[cfg(not(target_arch = "wasm32"))]
pub mod pending;
#[cfg(not(target_arch = "wasm32"))]
pub mod warning;

#[cfg(not(target_arch = "wasm32"))]
pub use card::{
    ApprovalAction, ApprovalCardController, ApprovalCardGeometry, ApprovalCardInput,
    ApprovalCompositionState, ApprovalDecisionRequest, ApprovalSubject, ApprovalWarningCopy,
    approval_card, approval_card_with_geometry,
};
#[cfg(not(target_arch = "wasm32"))]
pub use locales::copy_for_locale;
pub use locales::{ApprovalCopy, ApprovalKey, copy_for_language};
#[cfg(not(target_arch = "wasm32"))]
pub use panel::{
    ApprovalPanelProjection, approval_panel_projection, resolve_localized_reason,
    resolve_localized_reason_with_chain,
};
#[cfg(not(target_arch = "wasm32"))]
pub use pending::{
    ApprovalAbortRegistration, ApprovalAbortSignal, ApprovalDecision, ApprovalPresentationRequest,
    PendingApproval, PendingApprovalError, PendingApprovalResult,
};
#[cfg(not(target_arch = "wasm32"))]
pub use warning::{
    ApprovalWarningController, WARNING_POINTER_GRACE_MS, WarningEscapeEffect, WarningEscapeEvent,
    WarningPointerType,
};
