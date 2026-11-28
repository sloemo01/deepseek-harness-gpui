//! Migration unit `u119c`: native conversation-root geometry and composer bar.

pub mod conversation_root;
pub mod input_bar;
pub mod layout;
pub mod prompt_error;

pub use conversation_root::{
    ConversationRootFrame, composer_card_max_width, composer_input_min_height,
};
pub use input_bar::{
    EnterSubmissionEffect, ImageAttachmentLimits, InputBar, InputBarDecision, InputBarEvent,
    InputBarFacts, InputBarProps, InputBarSlot, InputBarSlotRenderer, InputBarVariant, IntakeFile,
    NoticeKind, attachment_error_text, claim_hint, derive_input_bar, enter_submission_effect,
    image_size_text, input_placeholder, intake_rejection, is_image_media_type, resolve_submit_mode,
};
pub use layout::{
    ComposerSeatGeometry, ConversationPresentation, ConversationSettling, ConversationWidthAxis,
    HeroComposerGeometry, WidthHandleGeometry, composer_seat_geometry, conversation_width_axis,
    hero_composer_geometry, width_handle_geometry,
};
pub use prompt_error::{
    PromptErrorSurface, PromptErrorToast, PromptErrorToastMachine, PromptOperation,
    prompt_error_text,
};
