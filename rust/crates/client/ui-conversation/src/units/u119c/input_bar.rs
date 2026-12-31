//! Native GPUI composer bar corresponding to `InputBar.tsx`.
//!
//! Decision logic is kept platform-neutral in [`derive_input_bar`] and the
//! intake/image-label helpers. The GPUI entity below owns only focusable text
//! presentation, pointer/keyboard gestures, slot invocation, localized copy,
//! and exact InputBar/ConversationRoot geometry.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Context, Div, EventEmitter, FocusHandle,
    Focusable, KeyDownEvent, Pixels, Point, Render, Rgba, ScrollHandle, SharedString, Stateful, Subscription, Transformation,
    Window, canvas, div, point, prelude::*, px, radians, svg,
};
use dsh_ui_prelude::gpui::{Font, FontWeight, TextRun};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::icons::icon_asset_path;
use dsh_ui_prelude::metrics::{composer as composer_metrics, radius};
use dsh_ui_prelude::{ActiveTheme, IconWeight, icon};

use super::super::u117a::input_machine::{
    CommandClaim, InputPhase, InputSubmitMode, SubmissionSource,
};
use super::super::u117a::l10n;
use super::layout::{ConversationPresentation, conversation_width_axis};
use crate::units::u117c::PopoverViewport;
use dsh_client_ui_core::spring::Spring;
#[cfg(not(target_arch = "wasm32"))]
use crate::units::u117c::context_meter::{
    ContextMeterDispatch, ContextMeterGesture, ContextMeterState, render_context_meter,
};

mod arrival;
mod view;

pub use arrival::SuggestionMark;

/// What the suggestion showed in the last frame.
#[derive(Clone, Debug, Default)]
pub struct SuggestionProbe {
    /// It asked for another frame.
    pub moving: bool,
    pub glow: f32,
    pub light_runs: u32,
    pub lines: Vec<Bounds<Pixels>>,
    pub key: Option<Bounds<Pixels>>,
}

/// `.primary:disabled`.
const PRIMARY_DISABLED_OPACITY: f32 = 0.4;

/// Composer bar presentation variant.
pub type InputBarVariant = ConversationPresentation;

/// A finger's margin around a round button: the full height, and sideways only
/// half of the narrow toolbar's gap, so that two buttons never overlap.
fn round_button_slop() -> (dsh_ui_prelude::gpui::Pixels, dsh_ui_prelude::gpui::Pixels) {
    let tall = dsh_ui_prelude::touch::slop(composer_metrics::ROUND_BUTTON);
    (tall.min(px(4.0)), tall)
}

fn toolbar_gap(card_width: f32) -> f32 {
    if card_width - 16.0 <= 560.0 {
        8.0
    } else {
        composer_metrics::ROW_GAP
    }
}

/// Reactive facts projected by the owner. They intentionally mirror the
/// useInput/useSession/useProjection reads in `InputBar.tsx`; all branching is
/// pure and testable through [`derive_input_bar`].
#[derive(Clone, Debug, Default)]
pub struct InputBarFacts {
    pub live_input: bool,
    pub live_keyboard: bool,
    pub live_actions: bool,
    pub draft: String,
    pub draft_rev: u64,
    pub attachment_count: usize,
    pub queue_len: usize,
    /// The chat stands stopped with messages left and the owner can send them.
    pub resume_available: bool,
    /// The call that sends them is under way.
    pub resuming_queue: bool,
    /// What the button that sends them is called.
    pub resume_label: SharedString,
    pub phase: InputPhase,
    pub claim: Option<CommandClaim>,
    pub inert: bool,
    pub blocked: bool,
    pub removed: bool,
    pub running: bool,
    pub retryable_failure: bool,
    /// Whether the owner can execute the retry continuation. The oracle tests
    /// `retry !== undefined`; retryable failure alone does not offer Continue.
    pub retry_available: bool,
    pub pending_human_input: bool,
    pub history_open: bool,
    pub submission_pending: bool,
    pub reduced_motion: bool,
    pub subagent: bool,
    pub continuable_subagent: bool,
    pub plan_active: bool,
    pub has_goal: bool,
    pub command_menu_open: bool,
    /// The plus button was pressed and its menu opens once the chat exists. Keys
    /// still belong to the draft.
    pub command_menu_coming: bool,
    /// Live result of the trigger/menu arbitration for Enter. The owner computes
    /// highlight-sensitive arbitration; the native input consumes Enter when set.
    pub enter_claimed: bool,
    pub busy_enter: InputSubmitMode,
    pub workspace_trigger_available: bool,
    pub workspace_picker_open: bool,
    pub prompt_denied: bool,
    pub cancel_denied: bool,
    pub upload_denied: bool,
    /// Whether the owner has an add-files operation. The oracle includes
    /// `addFiles !== undefined` in the drop gate; capability denial alone is
    /// not enough to accept files.
    pub file_intake_available: bool,
    pub uploads_pending: bool,
    /// Exact localized explanation shown when Enter is held by pending uploads.
    pub uploads_held_text: SharedString,
    pub notice: Option<(NoticeKind, SharedString, u64)>,
    pub owner_placeholder: Option<SharedString>,
    /// Model-suggested next prompt, which an empty composer without an owner
    /// placeholder shows whole. Space, Tab or its button accepts it into the
    /// draft.
    pub suggestion: Option<SharedString>,
    /// Names the button that accepts the suggestion.
    pub suggestion_hint: SharedString,
    /// Set once the suggestion has been shown, so that its arrival plays once.
    pub suggestion_mark: Option<SuggestionMark>,
    /// The chat the suggestion belongs to.
    pub suggestion_chat: SharedString,
    /// That chat is still moving in; an arrival starts after it.
    pub suggestion_wait: bool,
    pub session_present: bool,
    /// Render the Permission and Model seats before a session exists (the
    /// web hero shows the defaults a new session starts with).
    pub hero_seats: bool,
    pub column_width: f32,
    pub user_width: Option<f32>,
    /// The column is a narrow frame of its own (DSH's small pinned chat):
    /// the card takes the side-chat clearance, 8px a side, and the column
    /// less 16px, while the bar stays docked with its dock.
    pub narrow_frame: bool,
    pub activity_expanded: bool,
    /// The voice call button, where the owner offers calls.
    pub voice: Option<VoiceButton>,
    /// Label of the add button while it cancels the expanded activity.
    pub activity_cancel_label: SharedString,
    /// Text scrollport cap in pixels a composer plugin sets; `None` keeps the
    /// original `--dsh-composer-text-max-height`.
    pub text_max_height: Option<f32>,
    /// Text scrollport floor in pixels a composer plugin sets.
    pub text_scroll_min_height: f32,
    /// Editable host floor in pixels a composer plugin sets.
    pub text_input_min_height: f32,
    /// Canonical `contextPressure` projection consumed by the oracle meter.
    #[cfg(not(target_arch = "wasm32"))]
    pub context_pressure: Option<crate::units::u117c::ContextPressureProjection>,
    /// Canonical `contextBreakdown` projection consumed by the oracle meter.
    #[cfg(not(target_arch = "wasm32"))]
    pub context_breakdown: Option<crate::units::u117c::ContextBreakdown>,
}

/// Notice level of the input machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Error,
}

/// Pure branch result of `InputBar.tsx`.
#[derive(Clone, Debug, PartialEq)]
pub struct InputBarDecision {
    pub live: bool,
    pub empty: bool,
    pub disabled: bool,
    pub locked: bool,
    pub model_seat_locked: bool,
    pub machine_busy: bool,
    pub sending: bool,
    pub workspace_trigger: bool,
    pub editor_disabled: bool,
    pub editable: bool,
    pub steering_available: bool,
    pub can_steer_queue: bool,
    pub primary_stops: bool,
    pub primary_retries: bool,
    pub primary_resumes_queue: bool,
    pub primary_disabled: bool,
    pub interruptible: bool,
    pub primary_submit_mode: InputSubmitMode,
    pub plain_message_draft: bool,
    pub primary_label_key: &'static str,
    pub show_primary: bool,
    pub can_accept_drop: bool,
}

impl Default for InputBarDecision {
    fn default() -> Self {
        derive_input_bar(&InputBarFacts::default())
    }
}

/// Submission-policy function from `input/submission-policy.ts`, adapted to
/// the boolean accelerated-chord fact the InputBar derives.
pub fn resolve_submit_mode(
    preferred: InputSubmitMode,
    running: bool,
    accelerated: bool,
    steering_available: bool,
) -> InputSubmitMode {
    crate::units::u121c::input::resolve_submit_mode(
        preferred,
        running,
        if accelerated {
            crate::units::u121c::input::ComposerSubmitGesture::Accelerated
        } else {
            crate::units::u121c::input::ComposerSubmitGesture::Enter
        },
        steering_available,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceButtonState {
    Idle,
    Connecting,
    /// The button ends the call.
    Live,
}

/// The voice call button. It takes the send button's place while there is
/// nothing to send, and keeps it during a call.
#[derive(Clone, Debug)]
pub struct VoiceButton {
    pub state: VoiceButtonState,
    pub label: SharedString,
    /// Why the last call did not start.
    pub note: Option<SharedString>,
}

impl VoiceButton {
    fn covers_send(&self, decision: &InputBarDecision) -> bool {
        self.state != VoiceButtonState::Idle
            || decision.primary_disabled
                && decision.empty
                && !decision.disabled
                && !decision.machine_busy
                && !decision.primary_resumes_queue
    }
}

/// Derive every boolean branch and primary-button mode exactly as the TSX does.
pub fn derive_input_bar(facts: &InputBarFacts) -> InputBarDecision {
    let live = facts.live_input && facts.live_keyboard && facts.live_actions;
    let empty = facts.draft.trim().is_empty() && facts.attachment_count == 0;
    let disabled = facts.removed || facts.inert || !live || facts.blocked;
    let locked = disabled;
    let model_seat_locked = facts.removed || facts.inert || !live;
    let machine_busy = matches!(
        facts.phase,
        InputPhase::Adjudicating | InputPhase::Submitting | InputPhase::Sending
    );
    let sending = facts.phase == InputPhase::Sending;
    let workspace_trigger = facts.inert && !facts.removed && facts.workspace_trigger_available;
    let editor_disabled = facts.removed || (locked && !workspace_trigger);
    let editable = live && !locked && !machine_busy;
    let steering_available = !facts.subagent || facts.continuable_subagent;
    let can_steer_queue = !locked
        && !machine_busy
        && !facts.command_menu_open
        && empty
        && facts.running
        && steering_available
        && facts.queue_len > 0;
    let primary_stops = facts.running && !facts.subagent && !sending && (empty || facts.blocked);
    let primary_resumes_queue = !facts.running
        && steering_available
        && empty
        && !disabled
        && !machine_busy
        && facts.phase == InputPhase::Plain
        && facts.resume_available;
    let primary_retries = !facts.running
        && !primary_resumes_queue
        && !facts.subagent
        && empty
        && facts.retryable_failure
        && facts.retry_available
        && !facts.pending_human_input
        && facts.history_open
        && !facts.submission_pending
        && !disabled
        && facts.queue_len == 0
        && facts.phase == InputPhase::Plain;
    let primary_disabled = if primary_stops {
        facts.cancel_denied
    } else {
        (!primary_retries && !primary_resumes_queue && empty)
            || disabled
            || machine_busy
            || facts.uploads_pending
            || primary_resumes_queue && facts.resuming_queue
    };
    let interruptible =
        facts.running && (facts.continuable_subagent || (sending && !facts.subagent));
    let primary_submit_mode =
        resolve_submit_mode(facts.busy_enter, facts.running, false, steering_available);
    let plain_message_draft =
        !empty && facts.phase == InputPhase::Plain && !facts.draft.trim_start().starts_with('/');
    let primary_label_key = if primary_stops {
        "input.stop"
    } else if sending {
        "input.sending"
    } else if primary_resumes_queue {
        "queue.resume"
    } else if primary_retries {
        "input.continue"
    } else if facts.running
        && steering_available
        && !disabled
        && !facts.uploads_pending
        && plain_message_draft
    {
        match primary_submit_mode {
            InputSubmitMode::Steer => "input.send.steer",
            InputSubmitMode::Queue => "input.send.queue",
        }
    } else {
        "input.send"
    };
    InputBarDecision {
        live,
        empty,
        disabled,
        locked,
        model_seat_locked,
        machine_busy,
        sending,
        workspace_trigger,
        editor_disabled,
        editable,
        steering_available,
        can_steer_queue,
        primary_stops,
        primary_retries,
        primary_resumes_queue,
        primary_disabled,
        interruptible,
        primary_submit_mode,
        plain_message_draft,
        primary_label_key,
        show_primary: !(if primary_stops {
            facts.cancel_denied
        } else {
            facts.prompt_denied
        }),
        can_accept_drop: !facts.upload_denied
            && facts.file_intake_available
            && (!facts.subagent || facts.continuable_subagent)
            && !locked
            && !machine_busy,
    }
}

/// The suggestion an empty composer shows and takes.
fn shown_suggestion(facts: &InputBarFacts) -> Option<SharedString> {
    let empty = facts.draft.is_empty() && facts.attachment_count == 0 && facts.owner_placeholder.is_none();
    facts.suggestion.clone().filter(|_| empty && !derive_input_bar(facts).disabled)
}

/// Placeholder priority: owner value, unavailable, steer queue, plan, default.
pub fn input_placeholder(
    language: &str,
    facts: &InputBarFacts,
    decision: &InputBarDecision,
) -> String {
    if let Some(owner) = &facts.owner_placeholder {
        return owner.to_string();
    }
    if let Some(suggestion) = &facts.suggestion
        && !decision.disabled
    {
        return suggestion.to_string();
    }
    let key = if decision.disabled {
        "placeholder.unavailable"
    } else if decision.can_steer_queue && !dsh_ui_prelude::touch::is() {
        // It names a key that a phone does not have.
        "placeholder.steerQueue"
    } else if facts.plan_active {
        "placeholder.plan"
    } else {
        "placeholder.default"
    };
    l10n::t(language, key, &[])
}

/// Claim ghost hint: localized `hint.<command>` wins over the machine's own hint.
pub fn claim_hint(language: &str, facts: &InputBarFacts) -> Option<String> {
    let claim = facts.claim.as_ref()?;
    let Some(suffix) = facts.draft.strip_prefix(&claim.token) else {
        return None;
    };
    if !matches!(facts.phase, InputPhase::Claimed | InputPhase::Submitting) || suffix.trim() != "" {
        return None;
    }
    let raw = claim.hint.as_deref()?;
    let name = if claim.name == "goal" && facts.has_goal {
        "goal.active"
    } else {
        claim.name.as_str()
    };
    let key = format!("hint.{name}");
    let translated = l10n::t(language, &key, &[]);
    if translated == format!("conversation:{key}") {
        Some(raw.to_owned())
    } else {
        Some(translated)
    }
}

/// Claimed command styling: the token in the link color with its argument
/// hint as inline ghost text, as the oracle claim chip renders.
fn claim_decoration(props: &InputBarProps, cx: &App) -> dsh_ui_prelude::composer::Decoration {
    let facts = &props.facts;
    let Some(claim) = facts.claim.as_ref() else {
        return Default::default();
    };
    if !facts.draft.starts_with(&claim.token) {
        return Default::default();
    }
    let palette = cx.theme().palette;
    let token = claim.token.trim_end().len();
    dsh_ui_prelude::composer::Decoration {
        accent: Some((token, palette.alias_link.into())),
        ghost: claim_hint(&props.language, facts)
            .map(|hint| (SharedString::from(hint), palette.alias_label_caption.into())),
    }
}

/// Host-advertised image limits used by intake pre-check and error copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageAttachmentLimits {
    pub media_types: &'static [&'static str],
    pub max_images_per_message: usize,
    pub max_image_bytes: u64,
    pub max_message_image_bytes: u64,
    pub max_image_dimension: u32,
}

/// File metadata available before native intake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntakeFile {
    pub media_type: String,
    pub bytes: u64,
    pub directory: bool,
}

pub fn is_image_media_type(value: &str) -> bool {
    matches!(
        value,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    )
}

/// `imageSizeText`: integral MiB has no decimal; fractional MiB keeps one.
pub fn image_size_text(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb.fract() == 0.0 {
        format!("{}MB", mb as u64)
    } else {
        format!("{mb:.1}MB")
    }
}

/// Refuse a would-be image-limit-breaking batch as a whole and return its copy key/args.
pub fn intake_rejection(
    language: &str,
    files: &[IntakeFile],
    existing_image_count: usize,
    existing_image_bytes: u64,
    continuable_child: bool,
    limits: Option<ImageAttachmentLimits>,
) -> Option<String> {
    if continuable_child
        && files
            .iter()
            .any(|file| file.directory || !is_image_media_type(&file.media_type))
    {
        return Some(l10n::t(language, "image.unsupportedType", &[]));
    }
    let limits = limits?;
    let images = files
        .iter()
        .filter(|file| limits.media_types.contains(&file.media_type.as_str()))
        .collect::<Vec<_>>();
    if existing_image_count + images.len() > limits.max_images_per_message {
        return Some(l10n::t(
            language,
            "image.tooMany",
            &[("count", &limits.max_images_per_message.to_string())],
        ));
    }
    if images
        .iter()
        .any(|file| file.bytes > limits.max_image_bytes)
    {
        return Some(l10n::t(
            language,
            "image.fileTooLarge",
            &[("size", &image_size_text(limits.max_image_bytes))],
        ));
    }
    let total = existing_image_bytes + images.iter().map(|file| file.bytes).sum::<u64>();
    if total > limits.max_message_image_bytes {
        return Some(l10n::t(
            language,
            "image.totalTooLarge",
            &[("size", &image_size_text(limits.max_message_image_bytes))],
        ));
    }
    None
}

/// Localized host attachment rejection copy (`attachmentErrorText`).
pub fn attachment_error_text(
    language: &str,
    reason: &str,
    limits: Option<ImageAttachmentLimits>,
) -> String {
    match reason {
        "MODEL_DOES_NOT_SUPPORT_IMAGES" => l10n::t(language, "image.modelUnsupported", &[]),
        "FILE_NOT_STAGED" => l10n::t(language, "file.notStaged", &[]),
        "IMAGE_TOO_MANY_PIXELS" => l10n::t(language, "image.tooManyPixels", &[]),
        "IMAGE_DIMENSION_TOO_LARGE" if limits.is_some() => l10n::t(
            language,
            "image.dimensionTooLarge",
            &[("size", &limits.unwrap().max_image_dimension.to_string())],
        ),
        "INVALID_IMAGE" | "IMAGE_TYPE_MISMATCH" => l10n::t(language, "image.unsupportedType", &[]),
        "TOO_MANY_IMAGES" if limits.is_some() => l10n::t(
            language,
            "image.tooMany",
            &[("count", &limits.unwrap().max_images_per_message.to_string())],
        ),
        "IMAGE_TOO_LARGE" if limits.is_some() => l10n::t(
            language,
            "image.fileTooLarge",
            &[("size", &image_size_text(limits.unwrap().max_image_bytes))],
        ),
        "IMAGES_TOO_LARGE" if limits.is_some() => l10n::t(
            language,
            "image.totalTooLarge",
            &[(
                "size",
                &image_size_text(limits.unwrap().max_message_image_bytes),
            )],
        ),
        _ => l10n::t(language, "image.sendFailed", &[("reason", reason)]),
    }
}

/// Result of one Enter gesture after busy-queue, upload, and busy-Enter arbitration.
/// Menu/IME claiming happens earlier inside the editor and therefore is not a
/// variant here.
#[derive(Clone, Debug, PartialEq)]
pub enum EnterSubmissionEffect {
    Ignore,
    SteerQueue,
    UploadsHeld,
    Submit { mode: InputSubmitMode },
}

/// Mirror `installDraftKeymap`'s submit callback ordering exactly: editable
/// gate, empty-draft accelerated queue steering, pending-upload explanation,
/// then queue/steer delivery resolution. Empty ordinary drafts are submitted to
/// the input machine, whose frozen-slot rules reject them; the view must not
/// pre-decide that machine concern.
pub fn enter_submission_effect(
    facts: &InputBarFacts,
    decision: &InputBarDecision,
    accelerated: bool,
) -> EnterSubmissionEffect {
    if !decision.editable {
        return EnterSubmissionEffect::Ignore;
    }
    if accelerated && decision.can_steer_queue {
        return EnterSubmissionEffect::SteerQueue;
    }
    if facts.uploads_pending {
        return EnterSubmissionEffect::UploadsHeld;
    }
    EnterSubmissionEffect::Submit {
        mode: resolve_submit_mode(
            facts.busy_enter,
            facts.running,
            accelerated,
            decision.steering_available,
        ),
    }
}

/// Slot positions declared by the composer contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputBarSlot {
    Overlay,
    Attachments,
    Placeholder,
    Permission,
    Plan,
    Left,
    Right,
    Model,
    Activity,
    Dock,
    /// While the activity seat is expanded or just collapsed: one line drawn
    /// above the card (dictated words).
    ActivityCaption,
}

/// Renderer bridge supplied by the slot integration layer. It is called during
/// render with the slot and whether that seat is locked.
pub type InputBarSlotRenderer =
    Box<dyn Fn(InputBarSlot, bool, PopoverViewport, &App) -> Option<AnyElement>>;

/// User-visible events emitted by the native composer.
#[derive(Clone, Debug, PartialEq)]
pub enum InputBarEvent {
    DraftChanged(String),
    Submit {
        draft: String,
        mode: InputSubmitMode,
        source: SubmissionSource,
    },
    /// Empty-draft accelerated Enter asks the owner to steer every pending queue row.
    SteerQueue,
    /// The main button of a stopped chat asks the owner to send the waiting messages.
    ResumeQueue,
    /// Enter is held by unfinished/failed uploads; payload is the exact localized explanation.
    UploadsHeld(SharedString),
    Stop,
    /// The voice button was pressed: start a call, or end the live one.
    Voice,
    RetryContinuation,
    ToggleCommandMenu,
    /// The pointer came to the composer, where a menu may be opened next.
    PointerEntered,
    /// Keyboard navigation while a trigger menu owns the composer.
    CommandMenuKey(String),
    RequestWorkspace,
    /// The shown suggestion was accepted as the draft.
    AcceptSuggestion(SharedString),
    /// The add button, turned into a close button, cancels the expanded
    /// activity (voice capture).
    CancelActivity,
}

/// Complete construction/update inputs for the composer bar.
pub struct InputBarProps {
    pub facts: InputBarFacts,
    pub variant: InputBarVariant,
    pub language: SharedString,
    pub render_slot: Option<InputBarSlotRenderer>,
}

/// Native InputBar entity. The owner updates [`InputBarProps::facts`] and
/// consumes [`InputBarEvent`]; slot bodies remain host-provided native elements.
pub struct InputBar {
    props: InputBarProps,
    editor: EntityInput,
    subscription: Subscription,
    applied_draft_rev: u64,
    editor_scroll: ScrollHandle,
    #[cfg(not(target_arch = "wasm32"))]
    context_meter: ContextMeterState,
    can_submit: Rc<Cell<bool>>,
    enter_claimed: Rc<Cell<bool>>,
    workspace_focus: FocusHandle,
    accessory_renderer: Option<Rc<dyn Fn(&App) -> AnyElement>>,
    model_space: Rc<Cell<f32>>,
    text_place: Rc<Cell<(Bounds<Pixels>, Point<Pixels>)>>,
    /// Routes menu navigation keys before the editor's key bindings claim them.
    _menu_keys: Subscription,
    /// Svelte-default spring driving the plus glyph's rotation toward its
    /// open-state X (45 degrees clockwise, per the interaction spec).
    plus_motion: Spring,
    /// Opacity of the controls an expanded activity hides: they fade back in.
    controls: Spring,
    arrivals: arrival::Arrivals,
    suggestion_places: Rc<RefCell<view::Places>>,
    suggestion_moving: bool,
    suggestion_glow: f32,
}

type EntityInput = dsh_ui_prelude::gpui::Entity<ComposerInput>;

/// Whether the composer's open trigger menu may take `key` away from the editor.
///
/// The oracle's trigger controller passes every key to the platform while an
/// IME composition owns it (`TriggerController.arbitrate`: `if (composing)
/// return 'pass'`, packages/client/ui-input-trigger/src/client/controller.ts),
/// so Escape during a composition cancels the composition instead of closing
/// the menu and stranding the composed characters in the draft.
pub fn menu_consumes_key(key: &str, composing: bool) -> bool {
    !composing
        && matches!(
            key,
            "up" | "down" | "home" | "end" | "enter" | "tab" | "escape"
        )
}

impl EventEmitter<InputBarEvent> for InputBar {}

impl InputBar {
    pub fn new(props: InputBarProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let decision = derive_input_bar(&props.facts);
        let can_submit = Rc::new(Cell::new(decision.editable));
        let enter_claimed = Rc::new(Cell::new(props.facts.enter_claimed));
        let editor = cx.new(|cx| {
            let mut input = ComposerInput::new(Draft::new(&props.facts.draft), "", cx);
            input.mark_app_names();
            let submit_gate = Rc::clone(&can_submit);
            input.set_can_submit(move |_| submit_gate.get());
            let enter_gate = Rc::clone(&enter_claimed);
            input.set_enter_arbitration(move |_| enter_gate.get());
            input
        });
        let subscription =
            cx.subscribe_in(&editor, window, |this, editor, event, _, cx| match event {
                ComposerInputEvent::DraftChanged => {
                    let text = editor.read(cx).draft().text().to_owned();
                    // Told by the text, since the keyboard of a phone sends no keys.
                    if text == " "
                        && let Some(suggestion) = shown_suggestion(&this.props.facts)
                        && !editor.read(cx).draft().composition_guard()
                    {
                        cx.emit(InputBarEvent::AcceptSuggestion(suggestion));
                        return;
                    }
                    this.props.facts.draft.clone_from(&text);
                    cx.emit(InputBarEvent::DraftChanged(text));
                    cx.notify();
                }
                ComposerInputEvent::Submit { modified } => {
                    let decision = derive_input_bar(&this.props.facts);
                    match enter_submission_effect(&this.props.facts, &decision, *modified) {
                        EnterSubmissionEffect::Ignore => {}
                        EnterSubmissionEffect::SteerQueue => cx.emit(InputBarEvent::SteerQueue),
                        EnterSubmissionEffect::UploadsHeld => cx.emit(InputBarEvent::UploadsHeld(
                            this.props.facts.uploads_held_text.clone(),
                        )),
                        EnterSubmissionEffect::Submit { mode } => {
                            let draft = editor.read(cx).draft().text().to_owned();
                            cx.emit(InputBarEvent::Submit {
                                draft,
                                mode,
                                source: SubmissionSource::Enter,
                            });
                        }
                    }
                }
            });
        let applied_draft_rev = props.facts.draft_rev;
        let editor_scroll = ScrollHandle::new();
        editor.update(cx, |editor, _| {
            editor.use_accent_caret();
            editor.follow_caret(editor_scroll.clone());
        });
        let owner = cx.weak_entity();
        let menu_keys = cx.intercept_keystrokes(move |event, window, cx| {
            let keystroke = &event.keystroke;
            let key = keystroke.key.as_str();
            if keystroke.modifiers.modified()
                || !matches!(
                    key,
                    "up" | "down" | "home" | "end" | "enter" | "tab" | "escape"
                )
            {
                return;
            }
            let _ = owner.update(cx, |this, cx| {
                if !this.editor.read(cx).focus_handle(cx).is_focused(window) {
                    return;
                }
                // An IME composition owns the key; the platform cancels it.
                if !menu_consumes_key(key, this.editor.read(cx).draft().composition_guard()) {
                    return;
                }
                if this.props.facts.command_menu_open {
                    cx.stop_propagation();
                    cx.emit(InputBarEvent::CommandMenuKey(key.to_owned()));
                } else if key == "tab"
                    && let Some(suggestion) = shown_suggestion(&this.props.facts)
                {
                    cx.stop_propagation();
                    cx.emit(InputBarEvent::AcceptSuggestion(suggestion));
                }
            });
        });
        #[cfg(not(target_arch = "wasm32"))]
        let mut context_meter = ContextMeterState::default();
        #[cfg(not(target_arch = "wasm32"))]
        context_meter.update(props.facts.context_pressure, props.facts.context_breakdown);
        Self {
            props,
            editor,
            subscription,
            applied_draft_rev,
            editor_scroll,
            plus_motion: Spring::from_duration(0.0, 0.3, 0.0),
            controls: Spring::from_duration(1.0, 0.35, 0.0),
            #[cfg(not(target_arch = "wasm32"))]
            context_meter,
            can_submit,
            enter_claimed,
            workspace_focus: cx.focus_handle(),
            accessory_renderer: None,
            model_space: Rc::new(Cell::new(f32::INFINITY)),
            text_place: Rc::default(),
            arrivals: Default::default(),
            suggestion_places: Rc::default(),
            suggestion_moving: false,
            suggestion_glow: 0.0,
            _menu_keys: menu_keys,
        }
    }

    /// Width the model seat can take without moving to its own line, as last
    /// painted; infinite before the first paint.
    /// Where the draft was last drawn in the window: the visible part of its
    /// field, and the top left corner of its text.
    pub fn text_place(&self) -> (Bounds<Pixels>, Point<Pixels>) {
        self.text_place.get()
    }

    pub fn suggestion_probe(&self) -> SuggestionProbe {
        let places = self.suggestion_places.borrow();
        SuggestionProbe {
            moving: self.suggestion_moving,
            glow: self.suggestion_glow,
            light_runs: self.arrivals.light_runs,
            lines: places.lines.clone(),
            key: places.key,
        }
    }

    pub fn model_space(&self) -> Rc<Cell<f32>> {
        self.model_space.clone()
    }

    /// The column width and narrow-frame fact the bar was last given: the
    /// card's width cap follows them, so the owner compares them with the
    /// column it draws.
    pub fn laid_out_for(&self) -> (f32, bool) {
        (self.props.facts.column_width, self.props.facts.narrow_frame)
    }

    /// The most height the draft may take before it scrolls.
    pub fn text_limit(&self) -> f32 {
        self.props.facts.text_max_height.unwrap_or(composer_metrics::TEXT_MAX_HEIGHT)
    }

    /// The height the draft took when it was last drawn.
    pub fn text_height(&self) -> Option<Pixels> {
        let height = self.editor_scroll.bounds().size.height;
        (height > px(0.0)).then_some(height)
    }

    pub fn editor(&self) -> EntityInput {
        self.editor.clone()
    }

    /// Render the owner-prop accessory row above the draft without changing the
    /// resident composer tree. Native hosts install a renderer because GPUI
    /// elements are single-use values rather than cloneable React nodes.
    pub fn set_accessory_renderer(
        &mut self,
        renderer: Option<Rc<dyn Fn(&App) -> AnyElement>>,
        cx: &mut Context<Self>,
    ) {
        self.accessory_renderer = renderer;
        cx.notify();
    }

    /// Say how much besides its text the message holds, which alone can be sent.
    pub fn set_attachment_count(&mut self, count: usize, cx: &mut Context<Self>) {
        self.props.facts.attachment_count = count;
        cx.notify();
    }

    pub fn facts(&self) -> &InputBarFacts {
        &self.props.facts
    }

    /// Publish fresh owner facts. External draft revisions replace the native
    /// document without resetting undo history on every echo of the same text.
    pub fn update(&mut self, props: InputBarProps, cx: &mut Context<Self>) {
        let replace_draft = props.facts.draft_rev != self.applied_draft_rev
            && props.facts.draft != self.editor.read(cx).draft().text();
        let decision = derive_input_bar(&props.facts);
        self.can_submit.set(decision.editable);
        self.enter_claimed.set(props.facts.enter_claimed);
        let decoration = claim_decoration(&props, cx);
        self.editor.update(cx, |editor, cx| {
            editor.set_placeholder("", cx);
            if replace_draft {
                editor.set_draft(Draft::new(&props.facts.draft), cx);
            }
            editor.set_decoration(decoration, cx);
        });
        self.applied_draft_rev = props.facts.draft_rev;
        #[cfg(not(target_arch = "wasm32"))]
        self.context_meter
            .update(props.facts.context_pressure, props.facts.context_breakdown);
        self.props = props;
        cx.notify();
    }

    /// Publish owner facts with a separately borrowed draft, reusing the
    /// resident text buffer for both editor echoes and external updates.
    pub fn update_with_draft(
        &mut self,
        mut props: InputBarProps,
        draft: &str,
        cx: &mut Context<Self>,
    ) {
        props.facts.draft = reuse_draft(&mut self.props.facts.draft, draft);
        self.update(props, cx);
    }

    fn emit_primary(&mut self, cx: &mut Context<Self>) {
        let decision = derive_input_bar(&self.props.facts);
        if decision.primary_disabled {
            return;
        }
        if decision.primary_stops {
            cx.emit(InputBarEvent::Stop);
        } else if decision.primary_resumes_queue {
            cx.emit(InputBarEvent::ResumeQueue);
        } else if decision.primary_retries {
            cx.emit(InputBarEvent::RetryContinuation);
        } else {
            let draft = self.editor.read(cx).draft().text().to_owned();
            cx.emit(InputBarEvent::Submit {
                draft,
                mode: decision.primary_submit_mode,
                source: SubmissionSource::Click,
            });
        }
    }

    fn stop_glyph(cx: &App) -> Div {
        div()
            .size(px(10.0))
            .rounded(px(3.0))
            .bg(cx.theme().palette.alias_label_on_color)
    }

    fn circular_button(
        id: &'static str,
        label: String,
        disabled: bool,
        primary: bool,
        sending: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let palette = cx.theme().palette;
        let tooltip_label: SharedString = label.clone().into();
        let (wide, tall) = round_button_slop();
        let mut button = div()
            .id(id)
            .debug_selector(move || id.into())
            .hit_slop(wide, tall)
            .flex()
            .flex_none()
            .w(px(composer_metrics::ROUND_BUTTON))
            .h(px(composer_metrics::ROUND_BUTTON))
            .items_center()
            .justify_center()
            .rounded(px(composer_metrics::ROUND_BUTTON / 2.0))
            .bg(if primary {
                let fill = palette.alias_button_info_fill;
                if disabled && !sending {
                    Rgba {
                        a: fill.a * PRIMARY_DISABLED_OPACITY,
                        ..fill
                    }
                } else {
                    fill
                }
            } else {
                palette.specific_selector
            })
            .text_color(if primary {
                palette.alias_label_on_color
            } else {
                palette.alias_label_primary
            })
            .when(disabled && !primary, |button| button.opacity(0.5))
            .when(!disabled, |button| {
                button.cursor_pointer().hover(move |style| {
                    style.bg(if primary {
                        palette.alias_button_info_hover
                    } else {
                        palette.alias_interactive_bg_hover_solid
                    })
                })
            });
        if !disabled {
            button = button
                .relative()
                .child(hint(id, tooltip_label, Side::Top).delay(500));
        }
        button.child(div().hidden().child(label))
    }

    /// The voice button, with what went wrong above it.
    fn voice_control(voice: &VoiceButton, reduced_motion: bool, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.theme().palette;
        let connecting = voice.state == VoiceButtonState::Connecting;
        let fill = palette.alias_button_info_hover;
        let pressed = |share: f32| Rgba { r: fill.r * share, g: fill.g * share, b: fill.b * share, a: fill.a };
        let glyph = if voice.state == VoiceButtonState::Live {
            icon("voice-end").size(14.0)
        } else {
            icon("voice-bars").size(20.0)
        };
        let mut button = div()
            .id("composer-voice")
            .hit_slop(round_button_slop().0, round_button_slop().1)
            .debug_selector(|| "composer-voice".into())
            .relative()
            .flex()
            .flex_none()
            .size(px(composer_metrics::ROUND_BUTTON))
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(fill)
            .child(glyph.color(palette.alias_label_on_color));
        if !connecting {
            button = button
                .cursor_pointer()
                .hover(move |style| style.bg(pressed(0.92)))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(InputBarEvent::Voice)))
                .child(hint("composer-voice", voice.label.clone(), Side::Top).delay(500));
        }
        let button = if connecting && !reduced_motion {
            button
                .with_animation(
                    "composer-voice-pulse",
                    Animation::new(Duration::from_millis(1100)).repeat(),
                    |button, t| button.opacity(1.0 - 0.45 * (1.0 - (t * std::f32::consts::TAU).cos()) / 2.0),
                )
                .into_any_element()
        } else {
            button.into_any_element()
        };
        div()
            .relative()
            .flex_none()
            .child(button)
            .children(voice.note.clone().map(|note| {
                div()
                    .absolute()
                    .right_0()
                    .bottom(px(composer_metrics::ROUND_BUTTON + 8.0))
                    .w(px(320.0))
                    .flex()
                    .justify_end()
                    .child(
                        div()
                            .max_w_full()
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .bg(palette.alias_bg_layer_3)
                            .shadow(cx.theme().elevation_prominent(palette.alias_border_l2))
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(palette.alias_label_primary)
                            .child(note),
                    )
            }))
            .into_any_element()
    }

    fn render_slot(
        &self,
        slot: InputBarSlot,
        locked: bool,
        viewport: PopoverViewport,
        cx: &App,
    ) -> Option<AnyElement> {
        self.props
            .render_slot
            .as_ref()
            .and_then(|render| render(slot, locked, viewport, cx))
    }
}

fn reuse_draft(current: &mut String, draft: &str) -> String {
    if current != draft {
        draft.clone_into(current);
    }
    std::mem::take(current)
}

impl Render for InputBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let facts = &self.props.facts;
        let decision = derive_input_bar(facts);
        let language = self.props.language.to_string();
        let palette = cx.theme().palette;
        let axis = conversation_width_axis(
            facts.column_width.max(1.0),
            facts.user_width,
            self.props.variant == ConversationPresentation::Embedded || facts.narrow_frame,
        );
        let hero = self.props.variant == ConversationPresentation::Hero;
        let popover_viewport = PopoverViewport::new(
            f32::from(window.viewport_size().width),
            f32::from(window.viewport_size().height),
        );
        let placeholder = input_placeholder(&language, facts, &decision);
        let primary_label = if decision.primary_resumes_queue {
            facts.resume_label.to_string()
        } else {
            l10n::t(&language, decision.primary_label_key, &[])
        };
        let stop_label = l10n::t(&language, "input.stop", &[]);
        let command_label = l10n::t(&language, "input.commands", &[]);

        let composer_text = cx.theme().typography.composer();
        let mut root = div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .pb(px(if hero { 0.0 } else { 4.0 }))
            .px(px(axis.side_clearance))
            .text_color(palette.alias_label_primary);

        if let Some((kind, text, seq)) = &facts.notice
            && *kind == NoticeKind::Info
        {
            root = root.child(
                div()
                    .id(SharedString::from(format!("input-notice-{seq}")))
                    .w_full()
                    .max_w(px(axis.composer_card_max_width))
                    .mb(px(6.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(radius::MD))
                    .bg(palette.alias_interactive_bg_hover)
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(palette.alias_label_secondary)
                    .child(text.clone()),
            );
        }

        let activity_seated = facts.live_input && (facts.session_present || facts.hero_seats);
        if activity_seated
            && let Some(caption) = self.render_slot(
                InputBarSlot::ActivityCaption,
                decision.locked,
                popover_viewport,
                cx,
            )
        {
            root = root.child(
                div()
                    .w_full()
                    .max_w(px(axis.composer_card_max_width))
                    .mb(px(6.0))
                    .child(caption),
            );
        }
        let input_present = facts.live_input && facts.session_present;
        let overlay = if facts.session_present {
            self.render_slot(InputBarSlot::Overlay, decision.locked, popover_viewport, cx)
        } else {
            None
        };
        let accessory = self
            .accessory_renderer
            .as_ref()
            .map(|renderer| renderer(cx));
        let attachments = self.render_slot(
            InputBarSlot::Attachments,
            decision.locked,
            popover_viewport,
            cx,
        );

        let claim_active = matches!(facts.phase, InputPhase::Claimed | InputPhase::Submitting)
            && facts
                .claim
                .as_ref()
                .is_some_and(|claim| facts.draft.starts_with(&claim.token));
        let show_placeholder = facts.draft.is_empty()
            && facts.attachment_count == 0
            && !claim_active
            && !self.editor.read(cx).draft().composition_guard();
        let suggestion = shown_suggestion(facts).filter(|_| show_placeholder);
        let frame = self.arrivals.step(arrival::Facts {
            now: dsh_ui_prelude::gpui::frame_now(),
            chat: &facts.suggestion_chat,
            suggestion: suggestion.as_ref(),
            draft: &facts.draft,
            mark: facts.suggestion_mark.as_ref(),
            reduced: facts.reduced_motion,
            wait: facts.suggestion_wait,
        });
        let colors = arrival::colors(&palette, cx.theme().appearance.is_dark());
        let suggestion_look = frame.as_ref().map(|frame| frame.look);
        self.suggestion_moving = frame.as_ref().is_some_and(|frame| frame.moving);
        self.suggestion_glow = suggestion_look.map_or(0.0, |look| look.glow);
        *self.suggestion_places.borrow_mut() = Default::default();
        if self.suggestion_moving {
            window.request_frame_here();
        }
        let placeholder_element = if show_placeholder && suggestion.is_none() {
            // Bare text: a wrapper div collapses to zero width inside the
            // docked nowrap box and ellipsizes the whole placeholder away.
            let fallback = placeholder.clone().into_any_element();
            let chained = if facts.session_present && decision.editable && !decision.can_steer_queue
            {
                self.render_slot(
                    InputBarSlot::Placeholder,
                    decision.locked,
                    popover_viewport,
                    cx,
                )
            } else {
                None
            };
            Some(chained.unwrap_or(fallback))
        } else {
            None
        };

        let input_min_height = px(if hero {
            composer_metrics::INPUT_MIN_HERO
        } else {
            composer_metrics::INPUT_MIN_DOCKED
        });
        let mut input = div()
            .w_full()
            .min_h(input_min_height)
            .relative()
            .child({
                let place = self.text_place.clone();
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let field = bounds.intersect(&window.content_mask().bounds);
                        place.set((field, bounds.origin + point(px(14.0), px(4.0))));
                    },
                )
                .absolute()
                .inset_0()
            })
            .pt(px(4.0))
            .pr(px(8.0))
            .pl(px(14.0))
            .text_color(if decision.editor_disabled {
                palette.alias_label_tertiary
            } else {
                palette.alias_label_primary
            });
        if decision.workspace_trigger {
            input = input
                .track_focus(&self.workspace_focus)
                .cursor_pointer()
                .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.emit(InputBarEvent::RequestWorkspace);
                    }
                }));
        } else {
            input = input
                .cursor_text()
                .on_mouse_down(
                    dsh_ui_prelude::gpui::MouseButton::Left,
                    cx.listener(|this, event, window, cx| {
                        if derive_input_bar(&this.props.facts).editable {
                            this.editor
                                .update(cx, |editor, cx| editor.mouse_down(event, window, cx));
                        }
                    }),
                )
                .child(self.editor.clone());
        }

        let card_width = axis
            .composer_card_max_width
            .min(facts.column_width - 2.0 * axis.side_clearance);
        let mut grow = div().relative().w_full().min_h(px(facts.text_input_min_height));
        grow = match frame {
            // The suggestion gives the height; the caret stands at its start.
            Some(frame) => {
                let word = arrival::space_word(&language);
                let key_font = Font {
                    weight: FontWeight::MEDIUM,
                    ..dsh_ui_prelude::gpui::font(cx.theme().typography.text_family.clone())
                };
                let shaped = window.text_system().shape_line(
                    word.into(),
                    px(11.0),
                    &[TextRun {
                        len: word.len(),
                        font: key_font,
                        color: palette.alias_label_primary.into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }],
                    None,
                );
                // The word, its room and the border.
                let key_width = f32::from(shaped.width).ceil() + 18.0;
                let look = frame.look;
                let key = div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(key_width * look.key_size))
                    .h(px(view::KEY_HEIGHT * look.key_size))
                    .rounded(px(6.0))
                    .border(px(1.0))
                    .border_color(colors.key_border)
                    .bg(colors.key_fill)
                    .text_size(px(11.0))
                    .line_height(px(15.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.alias_label_primary)
                    .opacity(look.key)
                    .child(word);
                let key = if frame.accepted {
                    key.into_any_element()
                } else {
                    let (label, text) = (facts.suggestion_hint.clone(), frame.text.clone());
                    let hover = colors.key_hover;
                    key.id("composer-suggestion-accept")
                        .debug_selector(|| "composer-suggestion-accept".into())
                        .relative()
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .active(|style| style.top(px(1.0)))
                        // The press must not take the caret out of the input.
                        .on_mouse_down(dsh_ui_prelude::gpui::MouseButton::Left, |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(InputBarEvent::AcceptSuggestion(text.clone()));
                        }))
                        .hit_slop(px(8.0), dsh_ui_prelude::touch::slop(24.0))
                        .child(hint("composer-suggestion-accept", label, Side::Top).delay(500))
                        .into_any_element()
                };
                let text = view::SuggestionText {
                    text: frame.text,
                    outgoing: frame.outgoing,
                    key,
                    key_width,
                    key_scale: look.key_size,
                    look,
                    rest: colors.rest,
                    light: colors.light,
                    blue: colors.blue,
                    near: colors.near,
                    far: colors.far,
                    from: frame.from.unwrap_or(f32::from(input_min_height)),
                    accepted: frame.accepted,
                    min: f32::from(input_min_height),
                    height: self.arrivals.height.clone(),
                    places: self.suggestion_places.clone(),
                };
                // Taffy also measures the card without a limit on its width and
                // keeps that height for the card's greatest width, so the text
                // needs a width of its own. It is the width the draft has.
                grow.child(input.absolute().top_0().left_0()).child(
                    div()
                        .w(px(card_width - composer_metrics::SCROLL_MARGIN_RIGHT))
                        .max_w_full()
                        .pl(px(14.0))
                        .pr(px(8.0))
                        .child(text),
                )
            }
            None => grow.child(input),
        };
        if let Some(placeholder_element) = placeholder_element {
            let mut placeholder_box = div()
                .absolute()
                .top(px(4.0))
                .left(px(0.0))
                // An explicit width lets truncated text measure against the
                // card; inset-only boxes measure at zero and show only "…".
                .w_full()
                .pl(px(14.0))
                .pr(px(8.0))
                .text_color(palette.alias_label_caption)
                .overflow_hidden()
                .child(placeholder_element);
            placeholder_box = if hero {
                placeholder_box.max_h(px(composer_text.line_height * 2.0))
            } else {
                placeholder_box.block().whitespace_nowrap().text_ellipsis()
            };
            grow = grow.child(placeholder_box);
        }
        let input_surface = div()
            .id("composer-input-surface")
            .debug_selector(|| "composer-input-surface".into())
            .w_full()
            .flex_none()
            .min_h(px(facts.text_scroll_min_height))
            .max_h(px(facts
                .text_max_height
                .unwrap_or(composer_metrics::TEXT_MAX_HEIGHT)))
            .overflow_y_scroll()
            .track_scroll(&self.editor_scroll)
            .mr(px(composer_metrics::SCROLL_MARGIN_RIGHT))
            .child(grow);

        let mut card = div()
            .id("composer-card")
            .debug_selector(|| "composer-card".into())
            .group("composer-card")
            // The card takes the width its seat really gives it, capped at
            // `card_width`. A fixed `card_width` clamped by `max_w_full` was
            // measured wider than it was laid out once the seat's gutters made
            // the column narrower, so a wrapping draft pushed the toolbar out
            // of the card.
            .w_full()
            .max_w(px(card_width))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(composer_metrics::CARD_GAP))
            .pt(px(composer_metrics::CARD_PADDING_TOP))
            .font_family(cx.theme().typography.text_family.clone())
            .text_size(px(composer_text.size))
            .line_height(px(composer_text.line_height))
            .rounded(px(composer_metrics::CARD_RADIUS))
            .smooth_corners()
            .bg(palette.specific_input_major)
            .shadow({
                let mut shadows = cx.theme().elevation_soft(if decision.workspace_trigger {
                    dsh_ui_prelude::gpui::rgba(0x00000000)
                } else {
                    palette.alias_border_l2
                });
                if let Some(look) = suggestion_look.filter(|look| look.halo > 0.0) {
                    shadows.extend(view::halo(&colors, look.halo));
                }
                shadows
            })
            .when(decision.workspace_trigger, |card| card.cursor_pointer())
            .on_hover(cx.listener(|_, entered: &bool, _, cx| {
                if *entered {
                    cx.emit(InputBarEvent::PointerEntered);
                }
            }))
            .when(!decision.workspace_trigger, |card| {
                card.on_mouse_down(
                    dsh_ui_prelude::gpui::MouseButton::Left,
                    cx.listener(|this, _, window, _cx| {
                        if derive_input_bar(&this.props.facts).editable {
                            window.focus(&this.editor.read(_cx).focus_handle(_cx));
                        }
                    }),
                )
            })
            .when(decision.workspace_trigger, |card| {
                card.on_click(cx.listener(|this, _, window, cx| {
                    window.focus(&this.workspace_focus);
                    cx.emit(InputBarEvent::RequestWorkspace);
                }))
            });
        if decision.workspace_trigger {
            card = card.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(composer_metrics::CARD_RADIUS))
                    .smooth_corners()
                    .border(px(1.0))
                    .border_dashed()
                    .border_color(palette.alias_border_l4)
                    .group_hover("composer-card", |style| {
                        style.border_color(palette.alias_state_business_primary)
                    }),
            );
        }
        if let Some(overlay) = overlay {
            card = card.child(
                div()
                    .absolute()
                    // The menu stays open on presses inside its seat, so the
                    // add button's second click reaches the button's toggle.
                    .inset_0()
                    .child(overlay),
            );
        }
        if let Some(accessory) = accessory {
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .pt(px(10.0))
                    .px(px(12.0))
                    .child(accessory),
            );
        }
        if let Some(look) = suggestion_look {
            card = card.child(view::backlight(self.suggestion_places.clone(), &colors, look));
        }
        // The attachments bring the gap below them, so that they can open and
        // close without a jump.
        card = card.child(match attachments {
            Some(attachments) => div()
                .flex()
                .flex_col()
                .w_full()
                .child(attachments)
                .child(input_surface)
                .into_any_element(),
            None => input_surface.into_any_element(),
        });

        let permission = if facts.session_present || facts.hero_seats {
            self.render_slot(
                InputBarSlot::Permission,
                decision.locked,
                popover_viewport,
                cx,
            )
        } else {
            None
        };
        let plan = if facts.session_present || facts.hero_seats {
            self.render_slot(InputBarSlot::Plan, decision.locked, popover_viewport, cx)
        } else {
            None
        };
        let left = if input_present {
            self.render_slot(InputBarSlot::Left, decision.locked, popover_viewport, cx)
        } else {
            None
        };
        let right = if input_present {
            self.render_slot(InputBarSlot::Right, decision.locked, popover_viewport, cx)
        } else {
            None
        };
        let model = if facts.session_present || facts.hero_seats {
            self.render_slot(
                InputBarSlot::Model,
                decision.model_seat_locked,
                popover_viewport,
                cx,
            )
        } else {
            None
        };
        // The hero offers dictation before a session exists, as the oracle does.
        let activity_present = facts.live_input && (facts.session_present || facts.hero_seats);
        let activity = if activity_present {
            self.render_slot(
                InputBarSlot::Activity,
                decision.locked,
                popover_viewport,
                cx,
            )
        } else {
            None
        };
        let control_gap = toolbar_gap(card_width);

        // The plus glyph rotates a small 45 degrees clockwise into its
        // open-state X on a svelte-default spring — same glyph, same size,
        // no shape morph — and springs back on close.
        // While an activity is expanded the add button stays in place and
        // turns into its close button.
        let plus_target = if facts.command_menu_open || facts.command_menu_coming || facts.activity_expanded {
            1.0
        } else {
            0.0
        };
        if facts.reduced_motion {
            self.plus_motion.snap(plus_target);
        } else {
            self.plus_motion.set_target(plus_target);
        }
        if self.plus_motion.tick() {
            window.request_frame_here();
        }
        let plus_degrees = self.plus_motion.value() * 45.0;
        if facts.activity_expanded {
            self.controls.snap(0.0);
        } else if facts.reduced_motion {
            self.controls.snap(1.0);
        } else {
            self.controls.set_target(1.0);
            if self.controls.tick() {
                window.request_frame_here();
            }
        }
        let controls = self.controls.value().clamp(0.0, 1.0);
        // svg is the only element carrying a transformation channel, so the
        // glyph is built directly rather than through the Icon wrapper.
        let plus_glyph = svg()
            .path(icon_asset_path("plus-outline", IconWeight::Medium))
            .size(px(14.0))
            .text_color(cx.theme().palette.alias_label_primary)
            .with_transformation(Transformation::rotate(radians(
                plus_degrees * std::f32::consts::PI / 180.0,
            )));
        let mut add = Self::circular_button(
            "composer-add",
            if facts.activity_expanded {
                facts.activity_cancel_label.to_string()
            } else {
                command_label
            },
            decision.locked && !facts.activity_expanded,
            false,
            false,
            cx,
        )
        .child(plus_glyph);
        if facts.activity_expanded {
            add = add.on_click(cx.listener(|_, _, _, cx| {
                cx.emit(InputBarEvent::CancelActivity);
            }));
        } else if !decision.locked {
            // The menu follows the press, as menus of the system do. Waiting for
            // the release adds the time a finger stays down.
            add = add
                .on_mouse_down(dsh_ui_prelude::gpui::MouseButton::Left, cx.listener(|_, _, _, cx| {
                    cx.emit(InputBarEvent::ToggleCommandMenu);
                }))
                .on_click(cx.listener(|_, event: &dsh_ui_prelude::gpui::ClickEvent, _, cx| {
                    if event.is_keyboard() {
                        cx.emit(InputBarEvent::ToggleCommandMenu);
                    }
                }));
        }

        let mut modes = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(control_gap))
            .opacity(controls);
        if let Some(permission) = permission {
            modes = modes.child(permission);
        }
        if let Some(plan) = plan {
            modes = modes.child(plan);
        }
        let mut tools = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(control_gap))
            .child(add);
        if !facts.activity_expanded {
            tools = tools.child(modes);
            if let Some(left) = left {
                tools = tools.child(div().opacity(controls).child(left));
            }
        }
        let tools_end = Rc::new(Cell::new(px(0.0)));
        if !facts.activity_expanded {
            let end = tools_end.clone();
            tools = tools.relative().child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), _, _| end.set(bounds.right()),
                )
                .absolute()
                .inset_0(),
            );
        }

        let mut trailing = if facts.activity_expanded {
            div().flex().flex_1()
        } else {
            // Oracle `.trailing` uses `margin-left: auto`; taffy keeps a trailing
            // gap beside an auto margin, so grow from the content basis and
            // pin the controls right.
            div().flex().flex_grow().justify_end()
        }
        .min_w_0()
        .items_center()
        .gap(px(control_gap));
        let mut standard_controls = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(dsh_ui_prelude::touch::pick(composer_metrics::ROW_GAP, 6.0)))
            .opacity(controls);
        if let Some(right) = right {
            standard_controls = standard_controls.child(right);
        }
        if let Some(model) = model {
            standard_controls = standard_controls.child(model);
        }
        if facts.activity_expanded {
            standard_controls = standard_controls.hidden();
        } else {
            let (space, bar) = (self.model_space.clone(), cx.entity_id());
            standard_controls = standard_controls.relative().child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let gap = px(composer_metrics::ROW_GAP);
                        let next = f32::from(bounds.right() - tools_end.get() - gap);
                        if (space.replace(next) - next).abs() > 0.1 {
                            window.on_next_frame(move |window, cx| {
                                window.only_moves(|_| cx.notify(bar));
                            });
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
        }
        trailing = trailing.child(standard_controls);
        if activity_present && let Some(activity) = activity {
            let seat = if facts.activity_expanded {
                div().flex().flex_1().min_w_0()
            } else {
                div().flex().flex_none().items_center()
            };
            trailing = trailing.child(seat.child(activity));
        } else if input_present || activity_present {
            // Oracle keeps the empty activity seat, and its gap, in the row.
            trailing = trailing.child(div().flex_none());
        }

        if decision.interruptible && !facts.cancel_denied {
            let mut stop = Self::circular_button(
                "composer-independent-stop",
                stop_label.clone(),
                false,
                true,
                false,
                cx,
            )
            .child(Self::stop_glyph(cx));
            stop = stop.on_click(cx.listener(|_, _, _, cx| cx.emit(InputBarEvent::Stop)));
            trailing = trailing.child(stop);
        }

        if let Some(voice) = facts.voice.as_ref().filter(|voice| voice.covers_send(&decision)) {
            trailing = trailing.child(Self::voice_control(voice, facts.reduced_motion, cx));
        } else if decision.show_primary {
            let icon_element: AnyElement = if decision.primary_stops {
                Self::stop_glyph(cx).into_any_element()
            } else if decision.sending {
                svg()
                    .path(icon_asset_path(
                        "composer-sending-exact",
                        IconWeight::Regular,
                    ))
                    .size(px(16.0))
                    .text_color(palette.alias_label_on_color)
                    .with_animation(
                        "composer-send-spin",
                        Animation::new(Duration::from_millis(if facts.reduced_motion {
                            2400
                        } else {
                            800
                        }))
                        .repeat(),
                        |element, progress| {
                            element.with_transformation(Transformation::rotate(radians(
                                progress * std::f32::consts::TAU,
                            )))
                        },
                    )
                    .into_any_element()
            } else if decision.primary_retries || decision.primary_resumes_queue {
                svg()
                    .path(icon_asset_path("triangle-right-fill", IconWeight::Regular))
                    .size(px(16.0))
                    .text_color(cx.theme().palette.alias_label_on_color)
                    .with_transformation(Transformation::scale(dsh_ui_prelude::gpui::size(
                        1.5, 1.5,
                    )))
                    .into_any_element()
            } else {
                let label = palette.alias_label_on_color;
                icon("composer-send-exact")
                    .size(16.0)
                    .color(if decision.primary_disabled {
                        // CSS fades the finished button, so the arrow blends
                        // with the card behind it and not with the fill.
                        palette.specific_input_major.blend(Rgba {
                            a: label.a * PRIMARY_DISABLED_OPACITY,
                            ..label
                        })
                    } else {
                        label
                    })
                    .into_any_element()
            };
            let mut primary = Self::circular_button(
                "composer-primary",
                primary_label,
                decision.primary_disabled,
                true,
                decision.sending,
                cx,
            )
            .child(icon_element);
            if !decision.primary_disabled {
                primary = primary.on_click(cx.listener(|this, _, _, cx| this.emit_primary(cx)));
            }
            trailing = trailing.child(primary);
        }

        // One line: the model's room is measured on it, and a model too wide
        // for that room shows as its icon. A wrapped row would measure a
        // whole free line and never give the room back.
        let mut control_row = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(dsh_ui_prelude::touch::pick(composer_metrics::ROW_GAP, 6.0)))
            .pt(px(4.0))
            .px(px(8.0))
            .pb(px(8.0))
            .min_w_0();
        control_row = control_row.child(tools).child(trailing);
        card = card.child(control_row);
        root = root.child(card);

        let dock = if self.props.variant == ConversationPresentation::Docked && input_present {
            self.render_slot(InputBarSlot::Dock, decision.locked, popover_viewport, cx)
        } else {
            None
        };
        let mut dock_row = div()
            .w_full()
            .max_w(px(axis.content_width))
            .mx_auto()
            .pt(px(4.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(12.0));
        if !hero {
            dock_row = dock_row.min_h(px(26.0));
        }
        let mut dock_has_content = false;
        if let Some(dock) = dock {
            dock_has_content = true;
            dock_row = dock_row.child(dock);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !facts.activity_expanded {
            let entity = cx.entity();
            let dispatch: ContextMeterDispatch = Rc::new(move |gesture, _, cx| {
                let _ = entity.update(cx, |this, cx| {
                    match gesture {
                        ContextMeterGesture::Toggle => this.context_meter.toggle(),
                        ContextMeterGesture::Close => this.context_meter.close(),
                    }
                    cx.notify();
                });
            });
            if let Some(meter) = render_context_meter(
                &self.context_meter,
                &language,
                &dispatch,
                popover_viewport,
                cx,
            ) {
                dock_has_content = true;
                dock_row = dock_row.child(meter);
            }
        }
        root.when(!hero || dock_has_content, |root| root.child(dock_row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_echo_and_owner_replacement_reuse_the_draft_buffer() {
        let draft = "first line\nsecond line café".repeat(500);
        let mut current = draft.clone();
        let allocation = current.as_ptr();
        let mut current = reuse_draft(&mut current, &draft);
        assert_eq!(current, draft);
        assert_eq!(current.as_ptr(), allocation);

        let current = reuse_draft(&mut current, "replacement\n📝");
        assert_eq!(current, "replacement\n📝");
        assert_eq!(current.as_ptr(), allocation);
    }

    #[test]
    fn open_menu_passes_every_key_while_an_ime_composition_owns_it() {
        // Oracle TriggerController.arbitrate: `if (composing) return 'pass'`.
        // Consuming Escape here would leave the composed characters in the
        // draft instead of letting the platform cancel the composition.
        for key in ["up", "down", "home", "end", "enter", "tab", "escape"] {
            assert!(!menu_consumes_key(key, true), "{key} must reach the IME");
            assert!(menu_consumes_key(key, false), "{key} belongs to the menu");
        }
        assert!(!menu_consumes_key("a", false));
        assert!(!menu_consumes_key("backspace", false));
    }

    #[test]
    fn compact_toolbar_gap_uses_content_width_inside_the_row_padding() {
        assert_eq!(toolbar_gap(576.0), 8.0);
        assert_eq!(toolbar_gap(577.0), 12.0);
    }

    #[test]
    fn suggestion_is_the_placeholder_below_the_owner_value() {
        let mut facts = facts();
        facts.suggestion = Some("Run the tests".into());
        let decision = derive_input_bar(&facts);
        assert_eq!(input_placeholder("en", &facts, &decision), "Run the tests");
        facts.owner_placeholder = Some("Pick a workspace".into());
        assert_eq!(input_placeholder("en", &facts, &decision), "Pick a workspace");
    }

    fn facts() -> InputBarFacts {
        InputBarFacts {
            live_input: true,
            live_keyboard: true,
            live_actions: true,
            session_present: true,
            column_width: 1_000.0,
            ..InputBarFacts::default()
        }
    }

    #[test]
    fn derivation_matches_ts_primary_branches() {
        let mut f = facts();
        assert!(derive_input_bar(&f).primary_disabled);
        f.draft = "hello".into();
        let d = derive_input_bar(&f);
        assert!(!d.primary_disabled);
        assert_eq!(d.primary_label_key, "input.send");
        f.running = true;
        f.busy_enter = InputSubmitMode::Steer;
        let d = derive_input_bar(&f);
        assert_eq!(d.primary_label_key, "input.send.steer");
        assert_eq!(d.primary_submit_mode, InputSubmitMode::Steer);
    }

    #[test]
    fn sending_locks_send_without_hiding_stop_for_an_active_turn() {
        let mut f = facts();
        f.phase = InputPhase::Sending;
        let sending = derive_input_bar(&f);
        assert!(sending.sending && sending.primary_disabled && sending.show_primary);
        assert!(!sending.editable && !sending.interruptible);
        assert_eq!(sending.primary_label_key, "input.sending");

        f.running = true;
        let sending = derive_input_bar(&f);
        assert!(sending.interruptible);
        assert!(!sending.primary_stops);

        f.phase = InputPhase::Adjudicating;
        assert!(!derive_input_bar(&f).sending);
    }

    #[test]
    fn steer_queue_hint_requires_empty_actionable_state() {
        let mut f = facts();
        f.running = true;
        f.queue_len = 2;
        assert!(derive_input_bar(&f).can_steer_queue);
        f.draft = "x".into();
        assert!(!derive_input_bar(&f).can_steer_queue);
    }

    #[test]
    fn a_phone_gets_no_hint_that_names_a_key() {
        let mut f = facts();
        f.running = true;
        f.queue_len = 2;
        let shown = || input_placeholder("en", &f, &derive_input_bar(&f));
        assert_eq!(shown(), "Cmd/Ctrl+Enter steers all queued messages");
        dsh_ui_prelude::touch::set(true);
        let on_a_phone = shown();
        dsh_ui_prelude::touch::set(false);
        assert!(on_a_phone.starts_with("Message or run a task"), "{on_a_phone}");
    }

    #[test]
    fn submit_policy_complements_accelerated_busy_enter() {
        assert_eq!(
            resolve_submit_mode(InputSubmitMode::Queue, true, true, true),
            InputSubmitMode::Steer
        );
        assert_eq!(
            resolve_submit_mode(InputSubmitMode::Steer, true, false, true),
            InputSubmitMode::Steer
        );
        assert_eq!(
            resolve_submit_mode(InputSubmitMode::Steer, false, true, true),
            InputSubmitMode::Queue
        );
    }

    #[test]
    fn image_size_format_matches_ts() {
        assert_eq!(image_size_text(10 * 1024 * 1024), "10MB");
        assert_eq!(image_size_text(10 * 1024 * 1024 + 512 * 1024), "10.5MB");
    }

    #[test]
    fn enter_effect_orders_steering_uploads_and_submission_like_oracle() {
        let mut f = facts();
        f.draft = "hello".into();
        f.running = true;
        f.busy_enter = InputSubmitMode::Queue;
        let d = derive_input_bar(&f);
        assert_eq!(
            enter_submission_effect(&f, &d, false),
            EnterSubmissionEffect::Submit {
                mode: InputSubmitMode::Queue
            }
        );
        f.uploads_pending = true;
        assert_eq!(
            enter_submission_effect(&f, &d, false),
            EnterSubmissionEffect::UploadsHeld
        );
        f.uploads_pending = false;
        f.draft.clear();
        f.queue_len = 2;
        let d = derive_input_bar(&f);
        assert_eq!(
            enter_submission_effect(&f, &d, true),
            EnterSubmissionEffect::SteerQueue
        );
    }

    #[test]
    fn enter_busy_queue_menu_upload_and_lock_matrix_matches_oracle() {
        let effect = |f: &InputBarFacts, accelerated: bool| {
            let decision = derive_input_bar(f);
            enter_submission_effect(f, &decision, accelerated)
        };
        let mut f = facts();
        f.draft = "hello".into();

        // Idle and non-continuable sessions degrade every gesture to queue.
        f.busy_enter = InputSubmitMode::Steer;
        assert_eq!(
            effect(&f, false),
            EnterSubmissionEffect::Submit {
                mode: InputSubmitMode::Queue
            }
        );
        f.running = true;
        f.subagent = true;
        f.continuable_subagent = false;
        assert_eq!(
            effect(&f, true),
            EnterSubmissionEffect::Submit {
                mode: InputSubmitMode::Queue
            }
        );

        // Running steer-capable plain Enter follows the preference; accelerated
        // Enter chooses the opposite. This applies equally to continuable children.
        for subagent in [false, true] {
            f.subagent = subagent;
            f.continuable_subagent = subagent;
            f.busy_enter = InputSubmitMode::Steer;
            assert_eq!(
                effect(&f, false),
                EnterSubmissionEffect::Submit {
                    mode: InputSubmitMode::Steer
                }
            );
            assert_eq!(
                effect(&f, true),
                EnterSubmissionEffect::Submit {
                    mode: InputSubmitMode::Queue
                }
            );
            f.busy_enter = InputSubmitMode::Queue;
            assert_eq!(
                effect(&f, false),
                EnterSubmissionEffect::Submit {
                    mode: InputSubmitMode::Queue
                }
            );
            assert_eq!(
                effect(&f, true),
                EnterSubmissionEffect::Submit {
                    mode: InputSubmitMode::Steer
                }
            );
        }

        // Frozen machine phases and blocked/removed composers refuse Enter. A
        // blocked running ordinary composer still keeps Stop as primary even
        // with a retained draft.
        f.subagent = false;
        f.continuable_subagent = false;
        f.phase = InputPhase::Sending;
        assert!(derive_input_bar(&f).interruptible);
        assert_eq!(effect(&f, false), EnterSubmissionEffect::Ignore);
        f.phase = InputPhase::Plain;
        assert!(!derive_input_bar(&f).interruptible);
        f.subagent = true;
        f.continuable_subagent = true;
        assert!(derive_input_bar(&f).interruptible);
        f.subagent = false;
        f.continuable_subagent = false;
        f.blocked = true;
        let decision = derive_input_bar(&f);
        assert!(decision.primary_stops);
        assert_eq!(effect(&f, false), EnterSubmissionEffect::Ignore);
        f.blocked = false;

        // Pending or failed uploads explain the hold before any delivery-mode
        // resolution; menu-open state removes only the whole-queue chord.
        f.uploads_pending = true;
        assert_eq!(effect(&f, false), EnterSubmissionEffect::UploadsHeld);
        f.uploads_pending = false;
        f.draft.clear();
        f.queue_len = 2;
        assert_eq!(effect(&f, true), EnterSubmissionEffect::SteerQueue);
        f.command_menu_open = true;
        assert_eq!(
            effect(&f, true),
            EnterSubmissionEffect::Submit {
                mode: InputSubmitMode::Steer
            }
        );
    }

    #[test]
    fn the_voice_button_stands_in_for_an_idle_send_button() {
        let button = |state| VoiceButton { state, label: "".into(), note: None };
        let covers = |state, facts: &InputBarFacts| button(state).covers_send(&derive_input_bar(facts));
        let idle = InputBarFacts { live_input: true, live_keyboard: true, live_actions: true, ..Default::default() };
        let draft = InputBarFacts { draft: "hello".into(), ..idle.clone() };
        let running = InputBarFacts { running: true, ..idle.clone() };
        let sending = InputBarFacts { phase: InputPhase::Sending, ..idle.clone() };
        let blocked = InputBarFacts { blocked: true, ..idle.clone() };
        assert!(covers(VoiceButtonState::Idle, &idle));
        for other in [&draft, &running, &sending, &blocked] {
            assert!(!covers(VoiceButtonState::Idle, other));
            assert!(covers(VoiceButtonState::Connecting, other));
            assert!(covers(VoiceButtonState::Live, other));
        }
    }

    #[test]
    fn whitespace_and_attachments_drive_stop_send_and_machine_semantics() {
        let mut f = facts();
        f.running = true;
        f.draft = "   ".into();
        let decision = derive_input_bar(&f);
        assert!(decision.empty);
        assert!(decision.primary_stops);
        f.attachment_count = 1;
        let decision = derive_input_bar(&f);
        assert!(!decision.empty);
        assert!(!decision.primary_stops);
        assert_eq!(decision.primary_label_key, "input.send.queue");
    }

    #[test]
    fn a_stopped_chat_with_waiting_messages_offers_to_send_them_on() {
        let mut f = facts();
        f.draft.clear();
        f.attachment_count = 0;
        f.running = false;
        assert!(derive_input_bar(&f).primary_disabled);

        f.resume_available = true;
        f.retryable_failure = true;
        f.retry_available = true;
        f.history_open = true;
        let decision = derive_input_bar(&f);
        assert!(decision.primary_resumes_queue && !decision.primary_disabled);
        assert!(!decision.primary_retries);
        assert_eq!(decision.primary_label_key, "queue.resume");

        // While the call runs the button stays, off, and the voice button does not take its place.
        f.resuming_queue = true;
        let decision = derive_input_bar(&f);
        assert!(decision.primary_resumes_queue && decision.primary_disabled);
        let voice = VoiceButton { state: VoiceButtonState::Idle, label: "Voice".into(), note: None };
        assert!(!voice.covers_send(&decision));

        f.draft = "typed".into();
        assert!(!derive_input_bar(&f).primary_resumes_queue);
        f.draft.clear();
        f.running = true;
        let decision = derive_input_bar(&f);
        assert!(!decision.primary_resumes_queue && decision.primary_stops);
    }

    #[test]
    fn retry_and_drop_require_their_owner_capabilities() {
        let mut f = facts();
        f.retryable_failure = true;
        f.history_open = true;
        assert!(!derive_input_bar(&f).primary_retries);
        f.retry_available = true;
        assert!(derive_input_bar(&f).primary_retries);

        assert!(!derive_input_bar(&f).can_accept_drop);
        f.file_intake_available = true;
        assert!(derive_input_bar(&f).can_accept_drop);
    }

    #[test]
    fn intake_rejects_whole_limit_breaking_batch() {
        let limits = ImageAttachmentLimits {
            media_types: &["image/png"],
            max_images_per_message: 1,
            max_image_bytes: 100,
            max_message_image_bytes: 150,
            max_image_dimension: 8192,
        };
        let files = vec![IntakeFile {
            media_type: "image/png".into(),
            bytes: 20,
            directory: false,
        }];
        assert!(intake_rejection("en", &files, 1, 0, false, Some(limits)).is_some());
        assert!(intake_rejection("en", &files, 0, 140, false, Some(limits)).is_some());
    }
}
