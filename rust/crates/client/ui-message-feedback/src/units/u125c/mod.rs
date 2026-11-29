//! Migration unit `u125c` for `packages/client/ui-message-feedback`.
//!
//! Native per-session feedback surface: durable compare-and-set feedback
//! mutations, conflict reconciliation from the authoritative reply, lazy seeding,
//! reconnect-safe resync ordering, dialog draft/toast state, exact categories,
//! localized user copy, and GPUI presentations for the message actions and dialog.

pub mod actions;
pub mod controller;
pub mod dialog;
pub mod locales;
pub mod overlay;
pub mod surface;
pub mod types;
pub mod view;

pub use actions::{
    InlineFailureCopy, MessageFeedbackActionController, MessageFeedbackControlState,
    begin_rating_choice, feedback_controls_visible, finish_retraction, load_failure_visible,
    resolve_rating_choice, seed_on_interaction,
};
pub use controller::{
    MessageFeedbackController, MessageFeedbackRemote, MessageFeedbackStatus, MessageFeedbackView,
    describe,
};
pub use dialog::{
    FeedbackDialogController, FeedbackDialogState, FeedbackDialogTarget, FeedbackSubmit,
};
pub use locales::{FeedbackCopy, copy_for_locale};
pub use overlay::FeedbackDialogView;
pub use surface::{FeedbackSurface, FeedbackSurfaceRegistry};
pub use types::*;
