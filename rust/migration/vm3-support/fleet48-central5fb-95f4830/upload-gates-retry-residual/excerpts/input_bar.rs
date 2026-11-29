//! Native GPUI composer bar corresponding to `InputBar.tsx`.
//!
//! Decision logic is kept platform-neutral in [`derive_input_bar`] and the
//! intake/image-label helpers. The GPUI entity below owns only focusable text
//! presentation, pointer/keyboard gestures, slot invocation, localized copy,
//! and exact InputBar/ConversationRoot geometry.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use dsh_ui_prelude::composer::{
    ComposerClipboardImage, ComposerEscapeKey, ComposerInput, ComposerInputEvent, Draft,
};
use dsh_ui_prelude::gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Div, EventEmitter, ExternalPaths,
    FocusHandle, Focusable, KeyDownEvent, Render, SharedString, Stateful, Subscription,
    Transformation, Window, div, prelude::*, px, radians, svg,
};
use dsh_ui_prelude::icons::icon_asset_path;
use dsh_ui_prelude::metrics::{composer as composer_metrics, radius};
use dsh_ui_prelude::{ActiveTheme, IconWeight, icon};

use super::super::u117a::input_machine::{
    CommandClaim, InputPhase, InputSubmitMode, SubmissionSource,
};
use super::super::u117a::l10n;
use super::layout::{ConversationPresentation, conversation_width_axis};
use crate::units::u117c::PopoverViewport;
use crate::units::u117c::context_meter::{
    ContextMeterDispatch, ContextMeterGesture, ContextMeterState, render_context_meter,
};
use crate::units::u119a::{ComposerAttachment, DraftFile, DraftFileUpload, DraftFileUploads};

/// Composer bar presentation variant.
pub type InputBarVariant = ConversationPresentation;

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
    pub subagent: bool,
    pub continuable_subagent: bool,
    pub plan_active: bool,
    pub has_goal: bool,
    pub command_menu_open: bool,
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
    pub toast: Option<(SharedString, u64)>,
    pub owner_placeholder: Option<SharedString>,
    pub session_present: bool,
    pub column_width: f32,
    pub user_width: Option<f32>,
    pub activity_expanded: bool,
    /// Canonical `contextPressure` projection consumed by the oracle meter.
    pub context_pressure: Option<crate::units::u117c::ContextPressureProjection>,
    /// Canonical `contextBreakdown` projection consumed by the oracle meter.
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

/// Submission-policy function from `input/submission-policy.ts`.
pub fn resolve_submit_mode(
    preferred: InputSubmitMode,
    running: bool,
    accelerated: bool,
    steering_available: bool,
) -> InputSubmitMode {
    if !running || !steering_available {
        return InputSubmitMode::Queue;
    }
    if !accelerated {
        return preferred;
    }
    match preferred {
        InputSubmitMode::Queue => InputSubmitMode::Steer,
        InputSubmitMode::Steer => InputSubmitMode::Queue,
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
    let primary_retries = !facts.running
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
        (!primary_retries && empty) || disabled || machine_busy || facts.uploads_pending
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

/// Placeholder priority: owner value, unavailable, steer queue, plan, default.
pub fn input_placeholder(
    language: &str,
    facts: &InputBarFacts,
    decision: &InputBarDecision,
) -> String {
    if let Some(owner) = &facts.owner_placeholder {
        return owner.to_string();
    }
    let key = if decision.disabled {
        "placeholder.unavailable"
    } else if decision.can_steer_queue {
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

/// Whether any draft attachment still holds the send, exactly mirroring the
/// oracle's owner-level derivation: generic files require a ready upload row
/// (including a row whose upload has failed), while images without an upload
/// row remain inline-image drafts and do not hold submission.
pub fn draft_uploads_pending(
    attachments: &[ComposerAttachment],
    uploads: &DraftFileUploads,
) -> bool {
    attachments.iter().any(|attachment| {
        let upload = uploads.get(attachment.id());
        if attachment.is_image() {
            upload.is_some_and(|upload| !matches!(upload, DraftFileUpload::Ready { .. }))
        } else {
            !matches!(upload, Some(DraftFileUpload::Ready { .. }))
        }
    })
}

/// First failed draft upload in attachment order, matching the oracle's copy selection.
pub fn first_failed_draft_upload<'a>(
    attachments: &[ComposerAttachment],
    uploads: &'a DraftFileUploads,
) -> Option<&'a DraftFileUpload> {
    attachments
        .iter()
        .filter_map(|attachment| uploads.get(attachment.id()))
        .find(|upload| matches!(upload, DraftFileUpload::Error { .. }))
}

/// Exact localized explanation for Enter held by unfinished or failed uploads.
pub fn uploads_held_text(
    language: &str,
    attachments: &[ComposerAttachment],
    uploads: &DraftFileUploads,
    limits: Option<ImageAttachmentLimits>,
) -> String {
    let Some(DraftFileUpload::Error { reason, .. }) =
        first_failed_draft_upload(attachments, uploads)
    else {
        return l10n::t(language, "file.stillUploading", &[]);
    };
    reason.as_deref().map_or_else(
        || l10n::t(language, "file.uploadFailed", &[]),
        |reason| attachment_error_text(language, reason, limits),
    )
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
}

/// Renderer bridge supplied by the slot integration layer. It is called during
/// render with the slot and whether that seat is locked.
pub type InputBarSlotRenderer =
    Box<dyn Fn(InputBarSlot, bool, PopoverViewport, &App) -> Option<AnyElement>>;

/// User-visible events emitted by the native composer.
#[derive(Clone, Debug, PartialEq)]
pub enum InputBarEvent {
    DraftChanged(String),
    ExternalFiles(Vec<PathBuf>),
    PasteFiles(Vec<DraftFile>),
    Submit {
        draft: String,
        mode: InputSubmitMode,
        source: SubmissionSource,
    },
    /// Empty-draft accelerated Enter asks the owner to steer every pending queue row.
    SteerQueue,
    /// Enter is held by unfinished/failed uploads; payload is the exact localized explanation.
    UploadsHeld(SharedString),
    Stop,
    RetryContinuation,
    ToggleCommandMenu,
    /// Keyboard navigation while a trigger menu owns the composer.
    CommandMenuKey(String),
    /// Escape reached the focused composer editor.
    Escape(ComposerEscapeKey),
    RequestWorkspace,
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
    context_meter: ContextMeterState,
    can_submit: Rc<Cell<bool>>,
    enter_claimed: Rc<Cell<bool>>,
    menu_open: Rc<Cell<bool>>,
    workspace_focus: FocusHandle,
    accessory_renderer: Option<Rc<dyn Fn(&App) -> AnyElement>>,
}

struct ComposerTooltip(SharedString);

impl Render for ComposerTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(radius::SM))
            .bg(palette.alias_tooltip_bg)
            .text_color(palette.alias_tooltip_label)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .whitespace_nowrap()
            .child(self.0.clone())
    }
}

type EntityInput = dsh_ui_prelude::gpui::Entity<ComposerInput>;

fn paste_image_files(images: &[ComposerClipboardImage]) -> Vec<DraftFile> {
    images
        .iter()
        .map(|image| {
            let extension = match image.media_type.as_str() {
                "image/jpeg" => "jpg",
                "image/webp" => "webp",
                "image/gif" => "gif",
                _ => "png",
            };
            DraftFile::new(
                format!("pasted-image.{extension}"),
                image.media_type.clone(),
                image.bytes.clone(),
            )
        })
        .collect()
}

impl EventEmitter<InputBarEvent> for InputBar {}

impl InputBar {
    pub fn new(props: InputBarProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let decision = derive_input_bar(&props.facts);
        let can_submit = Rc::new(Cell::new(decision.editable));
        let enter_claimed = Rc::new(Cell::new(props.facts.enter_claimed));
        let menu_open = Rc::new(Cell::new(props.facts.command_menu_open));
        let editor = cx.new(|cx| {
            let mut input = ComposerInput::new(Draft::new(&props.facts.draft), "", cx);
            let submit_gate = Rc::clone(&can_submit);
            input.set_can_submit(move |_| submit_gate.get());
            let enter_gate = Rc::clone(&enter_claimed);
            input.set_enter_arbitration(move |_| enter_gate.get());
            let menu_gate = Rc::clone(&menu_open);
            input.set_menu_open(move |_| menu_gate.get());
            input
        });
        let subscription =
            cx.subscribe_in(&editor, window, |this, editor, event, _, cx| match event {
                ComposerInputEvent::DraftChanged => {
                    let text = editor.read(cx).draft().text().to_owned();
                    this.props.facts.draft = text.clone();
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
                ComposerInputEvent::PasteImages(images) => {
                    cx.emit(InputBarEvent::PasteFiles(paste_image_files(images)));
                }
                ComposerInputEvent::CommandKey(key) => {
                    cx.emit(InputBarEvent::CommandMenuKey(key.clone()));
                }
                ComposerInputEvent::Escape(escape) => {
                    cx.emit(InputBarEvent::Escape(*escape));
                }
            });
        let applied_draft_rev = props.facts.draft_rev;
        let mut context_meter = ContextMeterState::default();
        context_meter.update(props.facts.context_pressure, props.facts.context_breakdown);
        Self {
            props,
            editor,
            subscription,
            applied_draft_rev,
            context_meter,
            can_submit,
            enter_claimed,
            menu_open,
            workspace_focus: cx.focus_handle(),
            accessory_renderer: None,
        }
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

    /// Publish fresh owner facts. External draft revisions replace the native
    /// document without resetting undo history on every echo of the same text.
    pub fn update(&mut self, props: InputBarProps, cx: &mut Context<Self>) {
        let replace_draft = props.facts.draft_rev != self.applied_draft_rev
            && props.facts.draft != self.editor.read(cx).draft().text();
        let decision = derive_input_bar(&props.facts);
        self.can_submit.set(decision.editable);
        self.enter_claimed.set(props.facts.enter_claimed);
        self.menu_open.set(props.facts.command_menu_open);

        self.editor.update(cx, |editor, cx| {
            editor.set_placeholder("", cx);
            if replace_draft {
                editor.set_draft(Draft::new(&props.facts.draft), cx);
            }
        });
        self.applied_draft_rev = props.facts.draft_rev;
        self.context_meter
            .update(props.facts.context_pressure, props.facts.context_breakdown);
        self.props = props;
        cx.notify();
    }

    fn emit_primary(&mut self, cx: &mut Context<Self>) {
        let decision = derive_input_bar(&self.props.facts);
        if decision.primary_disabled {
            return;
        }
        if decision.primary_stops {
            cx.emit(InputBarEvent::Stop);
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
        let mut button = div()
            .id(id)
            .flex()
            .flex_none()
            .w(px(composer_metrics::ROUND_BUTTON))
            .h(px(composer_metrics::ROUND_BUTTON))
            .items_center()
            .justify_center()
            .rounded(px(composer_metrics::ROUND_BUTTON / 2.0))
            .bg(if primary {
                palette.alias_button_info_fill
            } else {
                palette.specific_selector
            })
            .text_color(if primary {
                palette.alias_label_on_color
            } else {
                palette.alias_label_primary
            })
            .when(disabled, |button| {
                button.opacity(if primary {
                    if sending { 1.0 } else { 0.4 }
                } else {
                    0.5
                })
            })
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
                .tooltip(move |_, cx| cx.new(|_| ComposerTooltip(tooltip_label.clone())).into());
        }
        button.child(div().hidden().child(label))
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

impl Render for InputBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let facts = &self.props.facts;
        let decision = derive_input_bar(facts);
        let language = self.props.language.to_string();
        let palette = cx.theme().palette;
        let axis = conversation_width_axis(
            facts.column_width.max(1.0),
            facts.user_width,
            self.props.variant == ConversationPresentation::Embedded,
        );
        let hero = self.props.variant == ConversationPresentation::Hero;
        let popover_viewport = PopoverViewport::new(
            f32::from(window.viewport_size().width),
            f32::from(window.viewport_size().height),
        );
        let placeholder = input_placeholder(&language, facts, &decision);
        let hint = claim_hint(&language, facts);
        let primary_label = l10n::t(&language, decision.primary_label_key, &[]);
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
            .text_size(px(composer_text.size))
            .line_height(px(composer_text.line_height))
            .text_color(palette.alias_label_primary)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if !this.props.facts.command_menu_open {
                    return;
                }
                let key = event.keystroke.key.as_str();
                if matches!(key, "up" | "down" | "enter" | "tab" | "escape") {
                    cx.stop_propagation();
                    cx.emit(InputBarEvent::CommandMenuKey(key.to_owned()));
                }
            }));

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

        if let Some((text, seq)) = &facts.toast {
            root = root.child(
                div()
                    .id(SharedString::from(format!("input-toast-{seq}")))
                    .mb(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(radius::MD))
                    .bg(palette.alias_state_error_secondary)
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(palette.alias_state_error_primary)
                    .child(icon("warning-outline").size(14.0))
                    .child(text.clone()),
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
        let placeholder_element = if show_placeholder {
            let fallback = div().child(placeholder.clone()).into_any_element();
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

        let mut input = div()
            .w_full()
            .min_h(px(if hero {
                composer_metrics::INPUT_MIN_HERO
            } else {
                composer_metrics::INPUT_MIN_DOCKED
            }))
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
            input = input.child(self.editor.clone());
        }
        if let Some(hint) = hint {
            input = input.child(div().text_color(palette.alias_label_caption).child(hint));
        }

        let mut grow = div().relative().child(input);
        if let Some(placeholder_element) = placeholder_element {
            let mut placeholder_box = div()
                .absolute()
                .top(px(4.0))
                .right(px(8.0))
                .left(px(14.0))
                .text_color(palette.alias_label_caption)
                .overflow_hidden()
                .child(placeholder_element);
            placeholder_box = if hero {
                placeholder_box.max_h(px(composer_text.line_height * 2.0))
            } else {
                placeholder_box.whitespace_nowrap().text_ellipsis()
            };
            grow = grow.child(placeholder_box);
        }
        let input_surface = div()
            .id("composer-input-surface")
            .debug_selector(|| "composer-input-surface".into())
            .w_full()
            .max_h(px(composer_metrics::TEXT_MAX_HEIGHT))
            .overflow_y_scroll()
            .mr(px(composer_metrics::SCROLL_MARGIN_RIGHT))
            .child(grow);

        let mut card = div()
            .id("composer-card")
            .debug_selector(|| "composer-card".into())
            .group("composer-card")
            .w_full()
            .max_w(px(axis.composer_card_max_width))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(composer_metrics::CARD_GAP))
            .pt(px(composer_metrics::CARD_PADDING_TOP))
            .rounded(px(composer_metrics::CARD_RADIUS))
            .bg(palette.specific_input_major)
            .shadow(cx.theme().elevation_soft(if decision.workspace_trigger {
                dsh_ui_prelude::gpui::rgba(0x00000000)
            } else {
                palette.alias_border_l2
            }))
            .when(decision.workspace_trigger, |card| card.cursor_pointer())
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
            })
            .when(decision.can_accept_drop, |card| {
                card.on_drop(cx.listener(|_, paths: &ExternalPaths, _, cx| {
                    cx.emit(InputBarEvent::ExternalFiles(paths.paths().to_vec()));
                    cx.stop_propagation();
                }))
            });
        if decision.workspace_trigger {
            card = card.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(composer_metrics::CARD_RADIUS))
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
                    .top(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .h(px(0.0))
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
        if let Some(attachments) = attachments {
            card = card.child(attachments);
        }
        card = card.child(input_surface);

        let permission = if facts.session_present {
            self.render_slot(
                InputBarSlot::Permission,
                decision.locked,
                popover_viewport,
                cx,
            )
        } else {
            None
        };
        let plan = if facts.session_present {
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
        let model = if facts.session_present {
            self.render_slot(
                InputBarSlot::Model,
                decision.model_seat_locked,
                popover_viewport,
                cx,
            )
        } else {
            None
        };
        let activity = if input_present {
            self.render_slot(
                InputBarSlot::Activity,
                decision.locked,
                popover_viewport,
                cx,
            )
        } else {
            None
        };
        let control_gap = if axis.composer_card_max_width <= 560.0 {
            8.0
        } else {
            composer_metrics::ROW_GAP
        };

        let mut add = Self::circular_button(
            "composer-add",
            command_label,
            decision.locked,
            false,
            false,
            cx,
        )
        .child(icon("plus-outline").weight(IconWeight::Medium).size(14.0));
        if !decision.locked {
            add = add.on_click(cx.listener(|_, _, _, cx| {
                cx.emit(InputBarEvent::ToggleCommandMenu);
            }));
        }

        let mut modes = div().flex().min_w_0().items_center().gap(px(control_gap));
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
            .child(add)
            .child(modes);
        if let Some(left) = left {
            tools = tools.child(left);
        }
        if facts.activity_expanded {
            tools = tools.hidden();
        }

        let mut trailing = if facts.activity_expanded {
            div().flex().flex_1()
        } else {
            div().flex().flex_none().ml_auto()
        }
        .min_w_0()
        .items_center()
        .gap(px(control_gap));
        let mut standard_controls = div().flex().min_w_0().items_center().gap(px(control_gap));
        if let Some(right) = right {
            standard_controls = standard_controls.child(right);
        }
        if let Some(model) = model {
            standard_controls = standard_controls.child(model);
        }
        if facts.activity_expanded {
            standard_controls = standard_controls.hidden();
        }
        trailing = trailing.child(standard_controls);
        if input_present && let Some(activity) = activity {
            let seat = if facts.activity_expanded {
                div().flex().flex_1().min_w_0()
            } else {
                div().flex().flex_none().items_center()
            };
            trailing = trailing.child(seat.child(activity));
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
            .child(icon("stop-fill").size(16.0));
            // keepFocus in the oracle prevents the card-level editor focus grab
            // from replacing the hit target before mouseup emits click.
            stop = stop
                .on_mouse_down(
                    dsh_ui_prelude::gpui::MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(InputBarEvent::Stop)));
            trailing = trailing.child(stop);
        }

        if decision.show_primary {
            let icon_element: AnyElement = if decision.primary_stops {
                icon("stop-fill").size(16.0).into_any_element()
            } else if decision.sending {
                svg()
                    .path(icon_asset_path(
                        "composer-sending-exact",
                        IconWeight::Regular,
                    ))
                    .size(px(16.0))
                    .with_animation(
                        "composer-send-spin",
                        Animation::new(Duration::from_millis(800)).repeat(),
                        |element, progress| {
                            element.with_transformation(Transformation::rotate(radians(
                                progress * std::f32::consts::TAU,
                            )))
                        },
                    )
                    .into_any_element()
            } else if decision.primary_retries {
                svg()
                    .path(icon_asset_path("triangle-right-fill", IconWeight::Regular))
                    .size(px(16.0))
                    .with_transformation(Transformation::scale(dsh_ui_prelude::gpui::size(
                        1.5, 1.5,
                    )))
                    .into_any_element()
            } else {
                icon("composer-send-exact").size(16.0).into_any_element()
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
            if decision.primary_stops {
                primary = primary.on_mouse_down(
                    dsh_ui_prelude::gpui::MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                );
            }
            if !decision.primary_disabled {
                primary = primary.on_click(cx.listener(|this, _, _, cx| this.emit_primary(cx)));
            }
            trailing = trailing.child(primary);
        }

        let mut control_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(composer_metrics::ROW_GAP))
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
            .gap(px(12.0))
            .min_h(px(22.0));
        if let Some(dock) = dock {
            dock_row = dock_row.child(dock);
        }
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
                dock_row = dock_row.child(meter);
            }
        }
        root.child(dock_row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn steer_queue_hint_requires_empty_actionable_state() {
        let mut f = facts();
        f.running = true;
        f.queue_len = 2;
        assert!(derive_input_bar(&f).can_steer_queue);
        f.draft = "x".into();
        assert!(!derive_input_bar(&f).can_steer_queue);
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
    fn upload_gate_and_copy_follow_attachment_kind_status_and_order() {
        fn file(id: &str) -> ComposerAttachment {
            ComposerAttachment::File(crate::units::u119a::ComposerFileAttachment {
                id: id.into(),
                file: crate::units::u119a::DraftFile::new(id, "text/plain", b"x".to_vec()),
            })
        }
        fn image(id: &str) -> ComposerAttachment {
            ComposerAttachment::Image(crate::units::u119a::ComposerImageAttachment {
                id: id.into(),
                file: crate::units::u119a::DraftFile::new(id, "image/png", b"x".to_vec()),
                preview_url: format!("memory://{id}"),
                width: None,
                height: None,
            })
        }

        let mut uploads = DraftFileUploads::new();
        assert!(draft_uploads_pending(&[file("file")], &uploads));
        assert!(!draft_uploads_pending(&[image("image")], &uploads));
        uploads.insert(
            "image".into(),
            DraftFileUpload::Uploading {
                loaded: 0,
                total: None,
            },
        );
        assert!(draft_uploads_pending(&[image("image")], &uploads));
        uploads.insert(
            "image".into(),
            DraftFileUpload::Ready {
                receipt_id: "receipt".into(),
                file: None,
            },
        );
        assert!(!draft_uploads_pending(&[image("image")], &uploads));
        uploads.insert(
            "file".into(),
            DraftFileUpload::Ready {
                receipt_id: "receipt".into(),
                file: None,
            },
        );
        assert!(!draft_uploads_pending(&[file("file")], &uploads));

        let mut failed = DraftFileUploads::new();
        assert_eq!(
            uploads_held_text("en", &[file("file")], &failed, None),
            "Files are still uploading; send after they finish"
        );
        failed.insert(
            "file".into(),
            DraftFileUpload::Error {
                message: "boom".into(),
                reason: None,
            },
        );
        assert_eq!(
            uploads_held_text("en", &[file("file")], &failed, None),
            "Upload failed; click to retry"
        );
        failed.insert(
            "file".into(),
            DraftFileUpload::Error {
                message: "boom".into(),
                reason: Some("FILE_NOT_STAGED".into()),
            },
        );
        assert_eq!(
            uploads_held_text("en", &[file("file")], &failed, None),
            "The file has not finished uploading; re-add it and try again"
        );

        let mut ordered = DraftFileUploads::new();
        for (id, reason) in [
            ("z-later", "IMAGE_TOO_MANY_PIXELS"),
            ("a-earlier", "INVALID_IMAGE"),
        ] {
            ordered.insert(
                id.into(),
                DraftFileUpload::Error {
                    message: reason.into(),
                    reason: Some(reason.into()),
                },
            );
        }
        assert!(matches!(
            first_failed_draft_upload(&[file("z-later"), file("a-earlier")], &ordered),
            Some(DraftFileUpload::Error { reason, .. })
                if reason.as_deref() == Some("IMAGE_TOO_MANY_PIXELS")
        ));
    }

    #[test]
    fn pasted_clipboard_images_become_draft_files_without_losing_bytes() {
        let files = paste_image_files(&[
            ComposerClipboardImage {
                media_type: "image/png".into(),
                bytes: vec![1, 2, 3],
            },
            ComposerClipboardImage {
                media_type: "image/jpeg".into(),
                bytes: vec![4, 5],
            },
        ]);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].name, "pasted-image.png");
        assert_eq!(files[0].media_type, "image/png");
        assert_eq!(files[0].bytes, vec![1, 2, 3]);
        assert_eq!(files[1].name, "pasted-image.jpg");
        assert_eq!(files[1].bytes, vec![4, 5]);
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
