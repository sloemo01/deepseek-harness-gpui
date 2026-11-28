//! Native GPUI composer bar corresponding to `InputBar.tsx`.
//!
//! Decision logic is kept platform-neutral in [`derive_input_bar`] and the
//! intake/image-label helpers. The GPUI entity below owns only focusable text
//! presentation, pointer/keyboard gestures, slot invocation, localized copy,
//! and exact InputBar/ConversationRoot geometry.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Canvas, Context, Div, EventEmitter,
    Focusable, Hsla, PathBuilder, Pixels, Point, Render, SharedString, Stateful, Subscription,
    Window, canvas, div, point, prelude::*, px,
};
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
    pub reduced_motion: bool,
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

const INPUT_GLYPH_VIEW_BOX: f32 = 16.0;
const STOP_RECT_ORACLE: &str =
    r#"<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor" />"#;
const SENDING_CIRCLE_ORACLE: &str = r#"<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" strokeOpacity="0.35" strokeWidth="2" />"#;
const SENDING_ARC_ORACLE: &str = r#"<path d="M8 2a6 6 0 0 1 6 6" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />"#;
const SEND_ARROW_ORACLE_PATH: &str = "M8.3125 0.980183C8.66767 1.0531 8.97902 1.20418 9.2627 1.43233C9.48724 1.61297 9.73029 1.85793 9.97949 2.10714L14.707 6.83468L13.293 8.24874L9 3.95577V15.0417H7V3.95577L2.70703 8.24874L1.29297 6.83468L6.02051 2.10714C6.26971 1.85793 6.51277 1.61297 6.7373 1.43233C6.97662 1.23986 7.28445 1.04402 7.6875 0.980183C7.8973 0.947006 8.1031 0.95516 8.3125 0.980183Z";
const SENDING_SPIN_DURATION_MS: u64 = 800;
const SENDING_SPIN_REDUCED_DURATION_MS: u64 = 2400;
const STOP_RECT_X: f32 = 3.0;
const STOP_RECT_Y: f32 = 3.0;
const STOP_RECT_WIDTH: f32 = 10.0;
const STOP_RECT_HEIGHT: f32 = 10.0;
const STOP_RECT_RADIUS: f32 = 3.0;
const SENDING_CENTER: f32 = 8.0;
const SENDING_RADIUS: f32 = 6.0;
const SENDING_STROKE_WIDTH: f32 = 2.0;
const SENDING_TRACK_OPACITY: f32 = 0.35;

/// Primary action glyphs in the oracle's exact precedence order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputActionGlyph {
    Stop,
    Sending,
    Retry,
    Send,
}

fn sending_spin_duration_ms(reduced_motion: bool) -> u64 {
    if reduced_motion {
        SENDING_SPIN_REDUCED_DURATION_MS
    } else {
        SENDING_SPIN_DURATION_MS
    }
}

fn primary_glyph(decision: &InputBarDecision) -> InputActionGlyph {
    if decision.primary_stops {
        InputActionGlyph::Stop
    } else if decision.sending {
        InputActionGlyph::Sending
    } else if decision.primary_retries {
        InputActionGlyph::Retry
    } else {
        InputActionGlyph::Send
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum OraclePathOp {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

struct OraclePathParser<'a> {
    text: &'a [u8],
    at: usize,
}

impl<'a> OraclePathParser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text: text.as_bytes(),
            at: 0,
        }
    }

    fn skip_separators(&mut self) {
        while self
            .text
            .get(self.at)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b',')
        {
            self.at += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip_separators();
        let byte = *self.text.get(self.at)?;
        if !byte.is_ascii_uppercase() {
            return None;
        }
        self.at += 1;
        Some(byte)
    }

    fn exhausted(&mut self) -> bool {
        self.skip_separators();
        self.at >= self.text.len()
    }

    fn number(&mut self) -> Option<f32> {
        self.skip_separators();
        let start = self.at;
        if matches!(self.text.get(self.at), Some(b'+') | Some(b'-')) {
            self.at += 1;
        }
        let mut digits = false;
        while self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
            digits = true;
            self.at += 1;
        }
        if self.text.get(self.at) == Some(&b'.') {
            self.at += 1;
            while self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
                digits = true;
                self.at += 1;
            }
        }
        if !digits {
            self.at = start;
            return None;
        }
        std::str::from_utf8(&self.text[start..self.at])
            .ok()?
            .parse()
            .ok()
    }
}

fn take_numbers<const N: usize>(parser: &mut OraclePathParser<'_>) -> Option<[f32; N]> {
    let mut values = [0.0; N];
    for value in &mut values {
        *value = parser.number()?;
    }
    Some(values)
}

/// Parse the absolute-command subset used by the oracle send arrow. Keeping
/// the source `d` string verbatim avoids a hand-redrawn substitute glyph.
fn parse_absolute_oracle_path(data: &str) -> Option<Vec<OraclePathOp>> {
    let mut parser = OraclePathParser::new(data);
    let mut ops = Vec::new();
    let mut current = (0.0, 0.0);
    while !parser.exhausted() {
        match parser.command()? {
            b'M' => {
                let [x, y] = take_numbers(&mut parser)?;
                ops.push(OraclePathOp::MoveTo(x, y));
                current = (x, y);
            }
            b'L' => {
                let [x, y] = take_numbers(&mut parser)?;
                ops.push(OraclePathOp::LineTo(x, y));
                current = (x, y);
            }
            b'H' => {
                let [x] = take_numbers(&mut parser)?;
                ops.push(OraclePathOp::LineTo(x, current.1));
                current.0 = x;
            }
            b'V' => {
                let [y] = take_numbers(&mut parser)?;
                ops.push(OraclePathOp::LineTo(current.0, y));
                current.1 = y;
            }
            b'C' => {
                let [c1x, c1y, c2x, c2y, x, y] = take_numbers(&mut parser)?;
                ops.push(OraclePathOp::CubicTo(c1x, c1y, c2x, c2y, x, y));
                current = (x, y);
            }
            b'Z' => ops.push(OraclePathOp::Close),
            _ => return None,
        }
    }
    Some(ops)
}

fn oracle_point_rotated(bounds: &Bounds<Pixels>, x: f32, y: f32, rotation: f32) -> Point<Pixels> {
    let (x, y) = if rotation == 0.0 {
        (x, y)
    } else {
        let center = INPUT_GLYPH_VIEW_BOX / 2.0;
        let dx = x - center;
        let dy = y - center;
        let (sin, cos) = rotation.sin_cos();
        (center + dx * cos - dy * sin, center + dx * sin + dy * cos)
    };
    let scale_x = f32::from(bounds.size.width) / INPUT_GLYPH_VIEW_BOX;
    let scale_y = f32::from(bounds.size.height) / INPUT_GLYPH_VIEW_BOX;
    point(
        px(f32::from(bounds.origin.x) + x * scale_x),
        px(f32::from(bounds.origin.y) + y * scale_y),
    )
}

fn oracle_point(bounds: &Bounds<Pixels>, x: f32, y: f32) -> Point<Pixels> {
    oracle_point_rotated(bounds, x, y, 0.0)
}

fn oracle_radii(bounds: &Bounds<Pixels>, rx: f32, ry: f32) -> Point<Pixels> {
    point(
        px(rx * f32::from(bounds.size.width) / INPUT_GLYPH_VIEW_BOX),
        px(ry * f32::from(bounds.size.height) / INPUT_GLYPH_VIEW_BOX),
    )
}

/// Clockwise tangent/corner points of the oracle stop rectangle in viewBox
/// coordinates. `width`/`height` are extents, so the rectangle ends at 13,
/// not at the 16px viewBox edge.
fn oracle_stop_outline() -> [(f32, f32); 8] {
    let left = STOP_RECT_X;
    let top = STOP_RECT_Y;
    let right = left + STOP_RECT_WIDTH;
    let bottom = top + STOP_RECT_HEIGHT;
    let radius = STOP_RECT_RADIUS;
    [
        (left + radius, top),
        (right - radius, top),
        (right, top + radius),
        (right, bottom - radius),
        (right - radius, bottom),
        (left + radius, bottom),
        (left, bottom - radius),
        (left, top + radius),
    ]
}

/// Vector geometry derived from the oracle circle/arc stroke values. The
/// annular arc is the stroke outline of `M8 2a6 6 0 0 1 6 6`: centerline
/// radius 6, stroke width 2, with radius-1 round caps at both endpoints.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OracleSendingGeometry {
    radius: f32,
    stroke_width: f32,
    track_opacity: f32,
    outer_radius: f32,
    inner_radius: f32,
    cap_radius: f32,
    track_right: (f32, f32),
    track_left: (f32, f32),
    outer_top: (f32, f32),
    outer_right: (f32, f32),
    inner_right: (f32, f32),
    inner_top: (f32, f32),
}

fn oracle_sending_geometry() -> OracleSendingGeometry {
    let center = SENDING_CENTER;
    let radius = SENDING_RADIUS;
    let cap_radius = SENDING_STROKE_WIDTH / 2.0;
    let outer_radius = radius + cap_radius;
    let inner_radius = radius - cap_radius;
    OracleSendingGeometry {
        radius,
        stroke_width: SENDING_STROKE_WIDTH,
        track_opacity: SENDING_TRACK_OPACITY,
        outer_radius,
        inner_radius,
        cap_radius,
        track_right: (center + radius, center),
        track_left: (center - radius, center),
        outer_top: (center, center - outer_radius),
        outer_right: (center + outer_radius, center),
        inner_right: (center + inner_radius, center),
        inner_top: (center, center - inner_radius),
    }
}

fn paint_oracle_stop(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let outline = oracle_stop_outline();
    let at = |x, y| oracle_point(&bounds, x, y);
    let vertex = |index: usize| {
        let (x, y) = outline[index];
        at(x, y)
    };
    let corner = oracle_radii(&bounds, STOP_RECT_RADIUS, STOP_RECT_RADIUS);
    let mut builder = PathBuilder::fill();
    builder.move_to(vertex(0));
    builder.line_to(vertex(1));
    builder.arc_to(corner, px(0.0), false, true, vertex(2));
    builder.line_to(vertex(3));
    builder.arc_to(corner, px(0.0), false, true, vertex(4));
    builder.line_to(vertex(5));
    builder.arc_to(corner, px(0.0), false, true, vertex(6));
    builder.line_to(vertex(7));
    builder.arc_to(corner, px(0.0), false, true, vertex(0));
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn paint_oracle_sending(bounds: Bounds<Pixels>, color: Hsla, rotation: f32, window: &mut Window) {
    let geometry = oracle_sending_geometry();
    let at = |x, y| oracle_point(&bounds, x, y);
    let spinning_at = |point: (f32, f32)| oracle_point_rotated(&bounds, point.0, point.1, rotation);
    let scale = (f32::from(bounds.size.width) + f32::from(bounds.size.height))
        / (INPUT_GLYPH_VIEW_BOX * 2.0);
    let track_color = Hsla {
        a: color.a * geometry.track_opacity,
        ..color
    };

    let mut track = PathBuilder::stroke(px(geometry.stroke_width * scale));
    let radius = oracle_radii(&bounds, geometry.radius, geometry.radius);
    track.move_to(at(geometry.track_right.0, geometry.track_right.1));
    track.arc_to(
        radius,
        px(0.0),
        true,
        true,
        at(geometry.track_left.0, geometry.track_left.1),
    );
    track.arc_to(
        radius,
        px(0.0),
        true,
        true,
        at(geometry.track_right.0, geometry.track_right.1),
    );
    track.close();
    if let Ok(path) = track.build() {
        window.paint_path(path, track_color);
    }

    // GPUI exposes stroke caps only through Lyon's concrete enum, so painting
    // the cap geometry as fill keeps this unit independent of a new transitive
    // dependency while preserving the oracle outline exactly at the native
    // 16px scale.
    let mut arc = PathBuilder::fill();
    arc.move_to(spinning_at(geometry.outer_top));
    arc.arc_to(
        oracle_radii(&bounds, geometry.outer_radius, geometry.outer_radius),
        px(0.0),
        false,
        true,
        spinning_at(geometry.outer_right),
    );
    arc.arc_to(
        oracle_radii(&bounds, geometry.cap_radius, geometry.cap_radius),
        px(0.0),
        false,
        true,
        spinning_at(geometry.inner_right),
    );
    arc.arc_to(
        oracle_radii(&bounds, geometry.inner_radius, geometry.inner_radius),
        px(0.0),
        false,
        false,
        spinning_at(geometry.inner_top),
    );
    arc.arc_to(
        oracle_radii(&bounds, geometry.cap_radius, geometry.cap_radius),
        px(0.0),
        false,
        true,
        spinning_at(geometry.outer_top),
    );
    arc.close();
    if let Ok(path) = arc.build() {
        window.paint_path(path, color);
    }
}

fn paint_oracle_send(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let Some(ops) = parse_absolute_oracle_path(SEND_ARROW_ORACLE_PATH) else {
        return;
    };
    let at = |x, y| oracle_point(&bounds, x, y);
    let mut builder = PathBuilder::fill();
    for op in ops {
        match op {
            OraclePathOp::MoveTo(x, y) => builder.move_to(at(x, y)),
            OraclePathOp::LineTo(x, y) => builder.line_to(at(x, y)),
            OraclePathOp::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                builder.cubic_bezier_to(at(x, y), at(c1x, c1y), at(c2x, c2y));
            }
            OraclePathOp::Close => builder.close(),
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OracleGlyphKind {
    Stop,
    Sending,
    Send,
}

/// Inline oracle glyph plus the animation angle applied by GPUI's animation
/// wrapper. Rotation is baked into the vector coordinates because GPUI's
/// transformation support is specific to its asset-backed SVG element.
#[derive(Clone, Copy, Debug)]
struct OracleGlyph {
    kind: OracleGlyphKind,
    color: Hsla,
    rotation: f32,
}

impl OracleGlyph {
    fn new(kind: OracleGlyphKind, color: impl Into<Hsla>) -> Self {
        Self {
            kind,
            color: color.into(),
            rotation: 0.0,
        }
    }

    fn with_rotation(mut self, rotation: f32) -> Self {
        self.rotation = rotation;
        self
    }
}

impl IntoElement for OracleGlyph {
    type Element = Canvas<()>;

    fn into_element(self) -> Self::Element {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| match self.kind {
                OracleGlyphKind::Stop => paint_oracle_stop(bounds, self.color, window),
                OracleGlyphKind::Sending => {
                    paint_oracle_sending(bounds, self.color, self.rotation, window);
                }
                OracleGlyphKind::Send => paint_oracle_send(bounds, self.color, window),
            },
        )
        .flex_none()
        .size(px(INPUT_GLYPH_VIEW_BOX))
    }
}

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
    /// Enter is held by unfinished/failed uploads; payload is the exact localized explanation.
    UploadsHeld(SharedString),
    Stop,
    RetryContinuation,
    ToggleCommandMenu,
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
}

type EntityInput = dsh_ui_prelude::gpui::Entity<ComposerInput>;

impl EventEmitter<InputBarEvent> for InputBar {}

impl InputBar {
    pub fn new(props: InputBarProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let language = props.language.to_string();
        let decision = derive_input_bar(&props.facts);
        let placeholder = input_placeholder(&language, &props.facts, &decision);
        let can_submit = Rc::new(Cell::new(decision.editable));
        let enter_claimed = Rc::new(Cell::new(props.facts.enter_claimed));
        let editor = cx.new(|cx| {
            let mut input = ComposerInput::new(Draft::new(&props.facts.draft), placeholder, cx);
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
                    this.props.facts.draft = text.clone();
                    cx.emit(InputBarEvent::DraftChanged(text));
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
        }
    }

    pub fn editor(&self) -> EntityInput {
        self.editor.clone()
    }

    /// Publish fresh owner facts. External draft revisions replace the native
    /// document without resetting undo history on every echo of the same text.
    pub fn update(&mut self, props: InputBarProps, cx: &mut Context<Self>) {
        let replace_draft = props.facts.draft_rev != self.applied_draft_rev
            && props.facts.draft != self.editor.read(cx).draft().text();
        let language = props.language.to_string();
        let decision = derive_input_bar(&props.facts);
        self.can_submit.set(decision.editable);
        self.enter_claimed.set(props.facts.enter_claimed);
        let placeholder = input_placeholder(&language, &props.facts, &decision);
        self.editor.update(cx, |editor, cx| {
            editor.set_placeholder(placeholder, cx);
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
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let palette = cx.theme().palette;
        div()
            .id(id)
            .flex()
            .flex_none()
            .w(px(composer_metrics::ROUND_BUTTON))
            .h(px(composer_metrics::ROUND_BUTTON))
            .items_center()
            .justify_center()
            .rounded(px(composer_metrics::ROUND_BUTTON / 2.0))
            .bg(if primary {
                if disabled {
                    palette.alias_button_primary_dimmed
                } else {
                    palette.alias_button_primary_fill
                }
            } else {
                palette.specific_selector
            })
            .text_color(if primary {
                palette.alias_label_on_color
            } else {
                palette.alias_label_primary
            })
            .when(disabled, |button| button.opacity(0.55))
            .when(!disabled, |button| {
                button.cursor_pointer().hover(move |style| {
                    style.bg(if primary {
                        palette.alias_button_primary_hover
                    } else {
                        palette.alias_interactive_bg_hover_solid
                    })
                })
            })
            .child(div().hidden().child(label))
    }

    /// Exact oracle stop glyph painted as vector geometry rather than
    /// approximated by nested rounded divs.
    fn stop_glyph(color: impl Into<Hsla>) -> OracleGlyph {
        OracleGlyph::new(OracleGlyphKind::Stop, color)
    }

    /// Exact oracle sending spinner: r=6 stroke-width=2 track at 35% opacity
    /// plus the round-capped quarter-circle arc.
    fn sending_glyph(color: impl Into<Hsla>) -> OracleGlyph {
        OracleGlyph::new(OracleGlyphKind::Sending, color)
    }

    /// Exact oracle send arrow path, not the product icon font's send glyph.
    fn send_glyph(color: impl Into<Hsla>) -> OracleGlyph {
        OracleGlyph::new(OracleGlyphKind::Send, color)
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

        let mut root = div()
            .flex()
            .flex_col()
            .w_full()
            .pb(px(if hero { 0.0 } else { 4.0 }))
            .px(px(axis.side_clearance))
            .text_size(px(14.0))
            .line_height(px(24.0))
            .text_color(palette.alias_label_primary);

        if let Some((kind, text, seq)) = &facts.notice
            && *kind == NoticeKind::Info
        {
            root = root.child(
                div()
                    .id(SharedString::from(format!("input-notice-{seq}")))
                    .mb(px(6.0))
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(px(radius::MD))
                    .bg(palette.alias_bg_layer_2)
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

        let overlay =
            self.render_slot(InputBarSlot::Overlay, decision.locked, popover_viewport, cx);
        let accessory: Option<AnyElement> = None;
        let attachments = self.render_slot(
            InputBarSlot::Attachments,
            decision.locked,
            popover_viewport,
            cx,
        );

        let mut input_surface = div()
            .w_full()
            .min_h(px(if hero {
                composer_metrics::INPUT_MIN_HERO
            } else {
                composer_metrics::INPUT_MIN_DOCKED
            }))
            .pt(px(4.0))
            .pr(px(8.0))
            .pl(px(14.0));
        if decision.workspace_trigger {
            input_surface = input_surface
                .cursor_pointer()
                .child(placeholder)
                .text_color(palette.alias_label_tertiary);
        } else {
            input_surface = input_surface.child(
                div()
                    .id("composer-text-scroll")
                    .max_h(px(composer_metrics::TEXT_MAX_HEIGHT))
                    .overflow_y_scroll()
                    .mr(px(composer_metrics::SCROLL_MARGIN_RIGHT))
                    .child(self.editor.clone()),
            );
        }
        if let Some(hint) = hint {
            input_surface =
                input_surface.child(div().text_color(palette.alias_label_tertiary).child(hint));
        }

        let mut card = div()
            .id("composer-card")
            .w_full()
            .max_w(px(axis.composer_card_max_width))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(composer_metrics::CARD_GAP))
            .pt(px(composer_metrics::CARD_PADDING_TOP))
            .rounded(px(composer_metrics::CARD_RADIUS))
            .border(px(0.5))
            .border_color(palette.alias_border_l2)
            .bg(palette.specific_input_major)
            .shadow(cx.theme().elevation_panel(palette.alias_border_l2))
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
                card.on_click(cx.listener(|_, _, _, cx| {
                    cx.emit(InputBarEvent::RequestWorkspace);
                }))
            });
        if let Some(overlay) = overlay {
            card = card.child(div().absolute().inset_0().child(overlay));
        }
        if let Some(accessory) = accessory {
            card = card.child(accessory);
        }
        if let Some(attachments) = attachments {
            card = card.child(attachments);
        }
        card = card.child(input_surface);

        let permission = self.render_slot(
            InputBarSlot::Permission,
            decision.locked,
            popover_viewport,
            cx,
        );
        let plan = self.render_slot(InputBarSlot::Plan, decision.locked, popover_viewport, cx);
        let left = self.render_slot(InputBarSlot::Left, decision.locked, popover_viewport, cx);
        let right = self.render_slot(InputBarSlot::Right, decision.locked, popover_viewport, cx);
        let model = self.render_slot(
            InputBarSlot::Model,
            decision.model_seat_locked,
            popover_viewport,
            cx,
        );
        let activity = self.render_slot(
            InputBarSlot::Activity,
            decision.locked,
            popover_viewport,
            cx,
        );

        let mut add =
            Self::circular_button("composer-add", command_label, decision.locked, false, cx)
                .child(icon("plus-outline").weight(IconWeight::Medium).size(14.0));
        if !decision.locked {
            add = add.on_click(cx.listener(|_, _, _, cx| {
                cx.emit(InputBarEvent::ToggleCommandMenu);
            }));
        }

        let mut tools = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(12.0))
            .child(add);
        if let Some(permission) = permission {
            tools = tools.child(permission);
        }
        if let Some(plan) = plan {
            tools = tools.child(plan);
        }
        if let Some(left) = left {
            tools = tools.child(left);
        }

        let mut trailing = div()
            .flex()
            .flex_none()
            .ml_auto()
            .items_center()
            .gap(px(12.0));
        if let Some(right) = right {
            trailing = trailing.child(right);
        }
        if let Some(model) = model {
            trailing = trailing.child(model);
        }
        if let Some(activity) = activity {
            trailing = trailing.child(activity);
        }

        if decision.interruptible && !facts.cancel_denied {
            let mut stop = Self::circular_button(
                "composer-independent-stop",
                stop_label.clone(),
                false,
                true,
                cx,
            )
            .child(Self::stop_glyph(palette.alias_label_on_color));
            stop = stop.on_click(cx.listener(|_, _, _, cx| cx.emit(InputBarEvent::Stop)));
            trailing = trailing.child(stop);
        }

        if decision.show_primary {
            let icon_element: AnyElement = match primary_glyph(&decision) {
                InputActionGlyph::Stop => {
                    Self::stop_glyph(palette.alias_label_on_color).into_any_element()
                }
                InputActionGlyph::Sending => Self::sending_glyph(palette.alias_label_on_color)
                    .with_animation(
                        "composer-send-spin",
                        Animation::new(Duration::from_millis(sending_spin_duration_ms(
                            facts.reduced_motion,
                        )))
                        .repeat(),
                        |element, progress| element.with_rotation(progress * std::f32::consts::TAU),
                    )
                    .into_any_element(),
                InputActionGlyph::Retry => {
                    icon("triangle-right-fill").size(16.0).into_any_element()
                }
                InputActionGlyph::Send => {
                    Self::send_glyph(palette.alias_label_on_color).into_any_element()
                }
            };
            let mut primary = Self::circular_button(
                "composer-primary",
                primary_label,
                decision.primary_disabled,
                true,
                cx,
            )
            .child(icon_element);
            if !decision.primary_disabled {
                primary = primary.on_click(cx.listener(|this, _, _, cx| this.emit_primary(cx)));
            }
            trailing = trailing.child(primary);
        }

        card = card.child(
            div()
                .flex()
                .items_center()
                .gap(px(composer_metrics::ROW_GAP))
                .pt(px(4.0))
                .px(px(8.0))
                .pb(px(8.0))
                .child(tools)
                .child(trailing),
        );
        root = root.child(card);

        let dock = if self.props.variant == ConversationPresentation::Docked {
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
    fn oracle_action_markup_is_pinned_verbatim() {
        assert_eq!(
            STOP_RECT_ORACLE,
            r#"<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor" />"#
        );
        assert!(SENDING_CIRCLE_ORACLE.contains(r#"cx="8" cy="8" r="6""#));
        assert!(SENDING_CIRCLE_ORACLE.contains(r#"strokeOpacity="0.35""#));
        assert!(SENDING_CIRCLE_ORACLE.contains(r#"strokeWidth="2""#));
        assert_eq!(
            SENDING_ARC_ORACLE,
            r#"<path d="M8 2a6 6 0 0 1 6 6" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />"#
        );
        assert!(SEND_ARROW_ORACLE_PATH.starts_with("M8.3125 0.980183C8.66767 1.0531"));
        assert!(SEND_ARROW_ORACLE_PATH.ends_with("8.3125 0.980183Z"));
        assert_eq!(SENDING_SPIN_DURATION_MS, 800);
        assert_eq!(SENDING_SPIN_REDUCED_DURATION_MS, 2400);
        assert_eq!(sending_spin_duration_ms(false), 800);
        assert_eq!(sending_spin_duration_ms(true), 2400);
    }

    #[test]
    fn stop_outline_uses_rect_extents_not_viewbox_edge() {
        assert_eq!(
            oracle_stop_outline(),
            [
                (6.0, 3.0),
                (10.0, 3.0),
                (13.0, 6.0),
                (13.0, 10.0),
                (10.0, 13.0),
                (6.0, 13.0),
                (3.0, 10.0),
                (3.0, 6.0),
            ]
        );
        assert_eq!(STOP_RECT_X + STOP_RECT_WIDTH, 13.0);
        assert_eq!(STOP_RECT_Y + STOP_RECT_HEIGHT, 13.0);
        assert_eq!(STOP_RECT_RADIUS, 3.0);
    }

    #[test]
    fn sending_geometry_is_derived_from_exact_circle_and_stroke_values() {
        let geometry = oracle_sending_geometry();
        assert_eq!(SENDING_CENTER, 8.0);
        assert_eq!(geometry.radius, 6.0);
        assert_eq!(geometry.stroke_width, 2.0);
        assert_eq!(geometry.track_opacity, 0.35);
        assert_eq!(geometry.outer_radius, 7.0);
        assert_eq!(geometry.inner_radius, 5.0);
        assert_eq!(geometry.cap_radius, 1.0);
        assert_eq!(geometry.track_right, (14.0, 8.0));
        assert_eq!(geometry.track_left, (2.0, 8.0));
        assert_eq!(geometry.outer_top, (8.0, 1.0));
        assert_eq!(geometry.outer_right, (15.0, 8.0));
        assert_eq!(geometry.inner_right, (13.0, 8.0));
        assert_eq!(geometry.inner_top, (8.0, 3.0));
    }

    #[test]
    fn send_arrow_oracle_path_expands_exact_absolute_commands() {
        let ops = parse_absolute_oracle_path(SEND_ARROW_ORACLE_PATH).unwrap();
        assert_eq!(ops.len(), 16);
        assert_eq!(ops[0], OraclePathOp::MoveTo(8.3125, 0.980183));
        assert_eq!(
            ops[1],
            OraclePathOp::CubicTo(8.66767, 1.0531, 8.97902, 1.20418, 9.2627, 1.43233)
        );
        assert!(ops.contains(&OraclePathOp::LineTo(9.0, 15.0417)));
        assert!(ops.contains(&OraclePathOp::LineTo(7.0, 15.0417)));
        assert!(ops.contains(&OraclePathOp::LineTo(7.0, 3.95577)));
        assert_eq!(ops.last(), Some(&OraclePathOp::Close));
        assert!(parse_absolute_oracle_path("m1 1").is_none());
        assert!(parse_absolute_oracle_path("M1").is_none());
    }

    #[test]
    fn spinner_rotation_is_clockwise_about_the_viewbox_center() {
        let bounds = Bounds {
            origin: point(px(0.0), px(0.0)),
            size: dsh_ui_prelude::gpui::size(px(16.0), px(16.0)),
        };
        let rotated = oracle_point_rotated(&bounds, 8.0, 2.0, std::f32::consts::FRAC_PI_2);
        assert!((f32::from(rotated.x) - 14.0).abs() < 0.001);
        assert!((f32::from(rotated.y) - 8.0).abs() < 0.001);
    }

    #[test]
    fn primary_glyph_selection_matches_oracle_precedence() {
        let mut f = facts();
        f.draft = "hello".into();
        assert_eq!(primary_glyph(&derive_input_bar(&f)), InputActionGlyph::Send);

        f.phase = InputPhase::Sending;
        assert_eq!(
            primary_glyph(&derive_input_bar(&f)),
            InputActionGlyph::Sending
        );

        let mut stop = facts();
        stop.running = true;
        assert_eq!(
            primary_glyph(&derive_input_bar(&stop)),
            InputActionGlyph::Stop
        );

        let mut retry = facts();
        retry.retryable_failure = true;
        retry.retry_available = true;
        retry.history_open = true;
        assert!(derive_input_bar(&retry).primary_retries);
        assert_eq!(
            primary_glyph(&derive_input_bar(&retry)),
            InputActionGlyph::Retry
        );
    }

    #[test]
    fn stop_visibility_state_derivation_matches_oracle_branches() {
        let mut ordinary = facts();
        ordinary.running = true;
        let decision = derive_input_bar(&ordinary);
        assert!(decision.primary_stops);
        assert!(!decision.interruptible);

        ordinary.draft = "steer this".into();
        let decision = derive_input_bar(&ordinary);
        assert!(!decision.primary_stops);
        assert!(!decision.interruptible);

        ordinary.blocked = true;
        assert!(derive_input_bar(&ordinary).primary_stops);
        ordinary.blocked = false;

        ordinary.phase = InputPhase::Sending;
        let decision = derive_input_bar(&ordinary);
        assert!(!decision.primary_stops);
        assert!(decision.interruptible);

        let mut child = facts();
        child.running = true;
        child.subagent = true;
        child.continuable_subagent = true;
        let decision = derive_input_bar(&child);
        assert!(!decision.primary_stops);
        assert!(decision.interruptible);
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
