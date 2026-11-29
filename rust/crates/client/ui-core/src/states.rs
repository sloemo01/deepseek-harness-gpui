//! Empty, loading, error, and retry presentation semantics ported from the oracle.
//!
//! These view models deliberately carry no pixels or platform types. They hold
//! the exact branch decisions, copy selection, timing, and geometry-independent
//! facts shared by native and browser renderers; `layout::metrics` owns the
//! matching lengths and motion constants.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::composer::input_machine::InputPhase;
use crate::locale::{MessageCatalog, ns};

/// Leaf directory name of the first-use Workspace, shared with the Host.
pub const DEFAULT_WORKSPACE_DIRECTORY: &str = "default-workspace";

/// `workspaceDisplayTitle`: the automatic first-use title reads in the active
/// language; user-supplied and other stored titles read verbatim.
pub fn workspace_display_title(title: &str, localized_default: &str) -> String {
    if title == DEFAULT_WORKSPACE_DIRECTORY {
        localized_default.to_owned()
    } else {
        title.to_owned()
    }
}

/// One Remote failure as the wire exposes it to presentation code.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFailure {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

/// Monotone Workspace-list arrival lifecycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceListPhase {
    #[default]
    Pending,
    Ready,
}

/// Stream/mutation-read state of a Workspace projection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceStreamState {
    Idle,
    #[default]
    Loading,
    Error,
}

/// Row visibility readiness used by the oracle workspace browser:
/// `phase === 'ready' && state !== 'loading'`. A terminal stream error keeps
/// the last complete rows visible rather than replacing them with an empty state.
pub fn workspace_rows_ready(phase: WorkspaceListPhase, state: WorkspaceStreamState) -> bool {
    phase == WorkspaceListPhase::Ready && state != WorkspaceStreamState::Loading
}

/// Workspace-picker branch input. Counts rather than menu items keep this
/// model independent of row rendering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspacePickerFacts {
    pub open: bool,
    pub pin_add: bool,
    pub add_entry_count: usize,
    pub add_only: bool,
    pub workspace_phase: WorkspaceListPhase,
    pub flow_busy: bool,
    pub flow_available: bool,
}

/// Exact popover/loading/retry posture of `WorkspacePicker.tsx`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspacePickerDecision {
    pub menu_is_empty: bool,
    pub list_settled: bool,
    pub add_is_the_only_entry: bool,
    pub menu_open: bool,
    pub loading_visible: bool,
    pub auto_open_directory_flow: bool,
    pub retry_enabled: bool,
}

/// Resolve the empty-menu, pending-list, single-action shortcut, and
/// folder-error retry branches in the oracle picker.
pub fn derive_workspace_picker(facts: &WorkspacePickerFacts) -> WorkspacePickerDecision {
    let menu_is_empty = !facts.pin_add && facts.add_entry_count == 0;
    let list_settled = facts.add_only || facts.workspace_phase == WorkspaceListPhase::Ready;
    let add_is_the_only_entry = !facts.pin_add && list_settled && facts.add_entry_count == 1;
    let menu_open = facts.open && !add_is_the_only_entry && !menu_is_empty;
    WorkspacePickerDecision {
        menu_is_empty,
        list_settled,
        add_is_the_only_entry,
        menu_open,
        loading_visible: facts.open
            && !add_is_the_only_entry
            && !menu_is_empty
            && facts.workspace_phase == WorkspaceListPhase::Pending,
        auto_open_directory_flow: facts.open && add_is_the_only_entry && !facts.flow_busy,
        retry_enabled: facts.flow_available,
    }
}

/// Maximum visible existing-workspace rows before the picker list scrolls.
pub const VISIBLE_WORKSPACE_ROWS: usize = 6;

/// Outcome of one workspace-directory adoption attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspaceAdoptionOutcome {
    Success { workspace_id: String },
    Failure { message: String },
}

/// Error-dialog/flow state after an adoption outcome. Both settlement kinds
/// close the directory flow; only failure opens the folder-error dialog whose
/// Choose-again retry reopens that flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceAdoptionDecision {
    pub flow_open: bool,
    pub error_open: bool,
    pub modal_error: Option<String>,
    pub picked_workspace_id: Option<String>,
}

/// Reduce the oracle adoption settlement exactly.
pub fn workspace_adoption_settled(outcome: WorkspaceAdoptionOutcome) -> WorkspaceAdoptionDecision {
    match outcome {
        WorkspaceAdoptionOutcome::Success { workspace_id } => WorkspaceAdoptionDecision {
            flow_open: false,
            error_open: false,
            modal_error: None,
            picked_workspace_id: Some(workspace_id),
        },
        WorkspaceAdoptionOutcome::Failure { message } => WorkspaceAdoptionDecision {
            flow_open: false,
            error_open: true,
            modal_error: Some(message),
            picked_workspace_id: None,
        },
    }
}

/// An occupant that unloads mid-interaction withdraws the open flow; an
/// already closed flow never opens itself when the occupant returns.
pub fn workspace_directory_flow_open(flow_open: bool, flow_available: bool) -> bool {
    flow_open && flow_available
}

/// Generic searchable Menu empty-status branch.
pub fn menu_search_empty_visible(empty_message_present: bool, item_count: usize) -> bool {
    empty_message_present && item_count == 0
}

/// Workspace facts needed for hero chip resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeroWorkspaceSummary {
    pub workspace_id: String,
    pub title: String,
    pub session_ids: Vec<String>,
}

/// Inputs of the empty-session hero chip-label flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeroWorkspaceFacts {
    pub session_id: Option<String>,
    pub cwd: Option<String>,
    pub workspaces_ready: bool,
    pub workspaces: Vec<HeroWorkspaceSummary>,
    pub pending_workspace_id: Option<String>,
}

fn stored_hero_workspace_title(facts: &HeroWorkspaceFacts) -> Option<String> {
    let session_workspace = facts.session_id.as_ref().and_then(|session_id| {
        facts
            .workspaces
            .iter()
            .find(|workspace| workspace.session_ids.iter().any(|id| id == session_id))
    });
    let pending = facts.pending_workspace_id.as_ref().and_then(|pending_id| {
        facts
            .workspaces
            .iter()
            .find(|workspace| &workspace.workspace_id == pending_id)
    });
    pending
        .map(|workspace| workspace.title.clone())
        .or_else(|| {
            if facts.session_id.is_none() {
                None
            } else if let Some(workspace) = session_workspace {
                Some(workspace.title.clone())
            } else if facts.workspaces_ready || facts.cwd.as_deref().unwrap_or("").is_empty() {
                None
            } else {
                Some(crate::workspace::tree::workspace_label(
                    facts.cwd.as_deref(),
                ))
            }
        })
}

/// Resolve the hero workspace chip label through the oracle precedence:
/// pending pick, owning Workspace, cwd bridge only while the list is loading,
/// otherwise the placeholder state (`None`).
pub fn hero_workspace_chip_title(
    facts: &HeroWorkspaceFacts,
    localized_default: &str,
) -> Option<String> {
    stored_hero_workspace_title(facts)
        .map(|stored| workspace_display_title(&stored, localized_default))
}

/// Whether the composer is the inert choose-workspace surface. The oracle
/// keeps the same input tree mounted and changes only its props.
pub fn hero_composer_is_workspace_inert(
    session_id_present: bool,
    hero: bool,
    chip_title_present: bool,
) -> bool {
    !session_id_present || (hero && !chip_title_present)
}

/// Pause between the latest workspace-search keystroke and the Host request.
pub const WORKSPACE_SEARCH_DEBOUNCE_MS: u64 = 250;
/// `session.search` wire bound, measured in JavaScript UTF-16 code units.
pub const WORKSPACE_SEARCH_QUERY_MAX_CODE_UNITS: usize = 500;

/// Keep controlled input and RPC payload inside the session-search wire
/// contract: remove NULs, cap at 500 UTF-16 code units, and never split a
/// surrogate pair at the cap.
pub fn sanitize_workspace_search_query(value: &str) -> String {
    let without_nul: String = value.chars().filter(|ch| *ch != '\0').collect();
    let units: Vec<u16> = without_nul.encode_utf16().collect();
    if units.len() <= WORKSPACE_SEARCH_QUERY_MAX_CODE_UNITS {
        return without_nul;
    }
    let mut end = WORKSPACE_SEARCH_QUERY_MAX_CODE_UNITS;
    let last = units[end - 1];
    let next = units.get(end).copied().unwrap_or(0);
    if (0xD800..=0xDBFF).contains(&last) && (0xDC00..=0xDFFF).contains(&next) {
        end -= 1;
    }
    String::from_utf16(&units[..end]).unwrap_or_default()
}

/// Trimmed query used by both local matching and the Host content request.
pub fn normalized_workspace_search_query(value: &str) -> String {
    sanitize_workspace_search_query(value).trim().to_owned()
}

/// Remote content-search state machine input (`RemoteSearchState`).
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteSearchState<T> {
    pub query: String,
    pub status: RemoteSearchStatus,
    pub items: Vec<T>,
    pub has_more: bool,
}

/// Content-search request lifecycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RemoteSearchStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    Error,
}

/// Effective remote state for the currently rendered query. A mismatch is
/// exactly a fresh loading state with no rows, never stale results.
pub fn effective_remote_search<'a, T>(
    state: &'a RemoteSearchState<T>,
    query: &str,
) -> (RemoteSearchStatus, &'a [T], bool) {
    if state.query == query {
        (state.status, &state.items, state.has_more)
    } else {
        (RemoteSearchStatus::Loading, &[], false)
    }
}

/// Skeleton count in the oracle search body: two while no local metadata row
/// is visible, one when local rows already show and content hits are pending.
pub fn search_skeleton_rows(pending: bool, visible_result_count: usize) -> usize {
    if !pending {
        0
    } else if visible_result_count == 0 {
        2
    } else {
        1
    }
}

/// Empty-search copy is shown only after pending content search settles.
pub fn search_empty_visible(pending: bool, visible_result_count: usize) -> bool {
    !pending && visible_result_count == 0
}

/// Session-list empty-state kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionEmptyKind {
    None,
    NoneArchived,
}

/// Presentation decision for the tree/flat-list empty state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionEmptyDecision {
    pub kind: SessionEmptyKind,
    pub icon: &'static str,
    pub text_key: &'static str,
    pub action_key: Option<&'static str>,
}

/// The archived-only empty view names its filter and offers the way back;
/// the ordinary empty view has no action.
pub fn session_empty_state(archived_only: bool) -> SessionEmptyDecision {
    if archived_only {
        SessionEmptyDecision {
            kind: SessionEmptyKind::NoneArchived,
            icon: "archive-outline",
            text_key: "empty.noneArchived",
            action_key: Some("empty.viewOthers"),
        }
    } else {
        SessionEmptyDecision {
            kind: SessionEmptyKind::None,
            icon: "queue-outline",
            text_key: "empty.none",
            action_key: None,
        }
    }
}

/// Full-opacity hold before toast fade when the owner names none.
pub const TOAST_HOLD_MS_DEFAULT: u64 = 3_000;
/// Toast fade duration. This duration and the unmount timer are one contract.
pub const TOAST_FADE_MS: u64 = 1_000;
/// Toast slide-in duration.
pub const TOAST_ENTER_MS: u64 = 160;

/// Toast lifecycle phase at one elapsed millisecond count after mount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastPhase {
    Entering,
    Holding,
    Fading,
    Done,
}

/// Shared Toast timing (`holdMs + fade` unmount; fade begins at `holdMs`).
pub fn toast_phase_at(elapsed_ms: u64, hold_ms: u64) -> ToastPhase {
    if elapsed_ms >= hold_ms + TOAST_FADE_MS {
        ToastPhase::Done
    } else if elapsed_ms >= hold_ms {
        ToastPhase::Fading
    } else if elapsed_ms >= TOAST_ENTER_MS {
        ToastPhase::Holding
    } else {
        ToastPhase::Entering
    }
}

/// Whether reduced motion removes the slide-in animation. The delayed opacity
/// fade and timed unmount remain in force.
pub fn toast_uses_slide_in(reduced_motion: bool) -> bool {
    !reduced_motion
}

/// Projected image attachment limits used in rejection copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageAttachmentLimits {
    pub max_image_bytes: u64,
    pub max_images_per_message: u64,
    pub max_message_image_bytes: u64,
    pub max_image_pixels: u64,
    pub max_image_dimension: u64,
    pub media_types: Vec<String>,
}

/// Byte count as user-facing megabytes (`10MB`, `2.5MB`).
pub fn image_size_text(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb.fract() == 0.0 {
        format!("{mb:.0}MB")
    } else {
        format!("{mb:.1}MB")
    }
}

/// Product copy for a host attachment rejection, exactly following
/// `attachmentErrorText` including its fallback to one send-failed diagnostic.
pub fn attachment_error_text(
    catalog: &MessageCatalog,
    reason: &str,
    limits: Option<&ImageAttachmentLimits>,
) -> String {
    match reason {
        "MODEL_DOES_NOT_SUPPORT_IMAGES" => catalog.text(ns::CONVERSATION, "image.modelUnsupported"),
        "FILE_NOT_STAGED" => catalog.text(ns::CONVERSATION, "file.notStaged"),
        "IMAGE_TOO_MANY_PIXELS" => catalog.text(ns::CONVERSATION, "image.tooManyPixels"),
        "IMAGE_DIMENSION_TOO_LARGE" if limits.is_some() => {
            let size = limits.expect("checked").max_image_dimension.to_string();
            catalog.text_with(
                ns::CONVERSATION,
                "image.dimensionTooLarge",
                &[("size", &size)],
            )
        }
        "INVALID_IMAGE" | "IMAGE_TYPE_MISMATCH" => {
            catalog.text(ns::CONVERSATION, "image.unsupportedType")
        }
        "TOO_MANY_IMAGES" if limits.is_some() => {
            let count = limits.expect("checked").max_images_per_message.to_string();
            catalog.text_with(ns::CONVERSATION, "image.tooMany", &[("count", &count)])
        }
        "IMAGE_TOO_LARGE" if limits.is_some() => {
            let size = image_size_text(limits.expect("checked").max_image_bytes);
            catalog.text_with(ns::CONVERSATION, "image.fileTooLarge", &[("size", &size)])
        }
        "IMAGES_TOO_LARGE" if limits.is_some() => {
            let size = image_size_text(limits.expect("checked").max_message_image_bytes);
            catalog.text_with(ns::CONVERSATION, "image.totalTooLarge", &[("size", &size)])
        }
        _ => catalog.text_with(ns::CONVERSATION, "image.sendFailed", &[("reason", reason)]),
    }
}

/// Transient composer error-banner copy for one prompt failure. Attachment
/// rejections use product recovery copy; writer contention uses its localized
/// guidance; all other failures retain `message (code)`.
pub fn prompt_error_toast_text(
    catalog: &MessageCatalog,
    code: &str,
    message: &str,
    details_reason: Option<&str>,
    limits: Option<&ImageAttachmentLimits>,
) -> String {
    if code == "session/writer-held" {
        return catalog.text(ns::CONVERSATION, "error.sessionInUse");
    }
    if matches!(
        code,
        "session/attachment-invalid" | "subagent/attachment-invalid"
    ) {
        return attachment_error_text(catalog, details_reason.unwrap_or(""), limits);
    }
    format!("{message} ({code})")
}

/// Facts consulted by the oracle input hub before an empty continuation is
/// submitted. All values are snapshots; no renderer branch may relax them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContinuationRetryFacts {
    pub projection_seq: Option<u64>,
    pub button_failure_seq: u64,
    pub running: bool,
    pub removed: bool,
    pub history_open: bool,
    pub subagent: bool,
    pub submission_pending: bool,
    pub input_phase: InputPhase,
    pub draft: String,
    pub attachment_count: usize,
    pub next_turn_count: usize,
    pub pending_user_input: bool,
    pub composer_blocked: bool,
}

/// Exact admission gate of `conversation.input.retry(id, failureSeq)`. Stale
/// failure buttons, active work, queued input, drafts, blocks, and pending
/// human input all leave the composer unchanged.
pub fn continuation_retry_admitted(facts: &ContinuationRetryFacts) -> bool {
    facts.projection_seq == Some(facts.button_failure_seq)
        && !facts.running
        && !facts.removed
        && facts.history_open
        && !facts.subagent
        && !facts.submission_pending
        && facts.input_phase == InputPhase::Plain
        && facts.draft.trim().is_empty()
        && facts.attachment_count == 0
        && facts.next_turn_count == 0
        && !facts.pending_user_input
        && !facts.composer_blocked
}

/// Shell-command settled status as the terminal primitive distinguishes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalSettledStatus {
    /// No exit information reached the view; this is the clean-settle case.
    Unknown,
    /// The command settled but no exit code was reported.
    NoExitCode,
    ExitCode(i32),
    Signal(String),
}

/// Pill/status branch of a settled terminal command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalStatusBranch {
    Clean,
    NoExitCode,
    ExitCode,
    Signal,
}

/// Exact `statusText` discriminator: signal first, explicit missing code next,
/// nonzero code next; omitted code or zero is clean.
pub fn terminal_status_branch(status: &TerminalSettledStatus) -> TerminalStatusBranch {
    match status {
        TerminalSettledStatus::Signal(_) => TerminalStatusBranch::Signal,
        TerminalSettledStatus::NoExitCode => TerminalStatusBranch::NoExitCode,
        TerminalSettledStatus::ExitCode(code) if *code != 0 => TerminalStatusBranch::ExitCode,
        TerminalSettledStatus::Unknown | TerminalSettledStatus::ExitCode(_) => {
            TerminalStatusBranch::Clean
        }
    }
}

/// Run dot state used by terminal output and other primitive failure rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimitiveStateDot {
    Done,
    Ongoing,
    Error,
}

/// Exact terminal run-state discriminator. `Unknown` means clean because the
/// primitive cannot know that anything went wrong.
pub fn terminal_run_state(running: bool, status: &TerminalSettledStatus) -> PrimitiveStateDot {
    if running {
        PrimitiveStateDot::Ongoing
    } else if terminal_status_branch(status) == TerminalStatusBranch::Clean {
        PrimitiveStateDot::Done
    } else {
        PrimitiveStateDot::Error
    }
}

/// Terminal empty/body decision. A running command with no visible parsed
/// output is banner-only; otherwise foreground commands render a body, and
/// that body is the localized no-output row when the parsed lines are blank.
pub fn terminal_empty_row_visible(
    background: bool,
    running: bool,
    parsed_output_empty: bool,
) -> bool {
    !background && (!running || !parsed_output_empty) && parsed_output_empty
}

/// Exact terminal copy-button visibility: an explicit copy payload always
/// shows; otherwise only a settled foreground command with visible output does.
pub fn terminal_copy_visible(
    explicit_copy_text: bool,
    background: bool,
    running: bool,
    parsed_output_empty: bool,
) -> bool {
    explicit_copy_text || (!background && !running && !parsed_output_empty)
}

/// Web-search empty decision: no answer text and zero sources. Undefined and
/// empty-string answers are equivalent here.
pub fn web_search_empty(answer: Option<&str>, source_count: usize) -> bool {
    answer.unwrap_or("").is_empty() && source_count == 0
}

/// Search-card empty decision; copy and result rows disappear together.
pub fn search_block_empty(row_count: usize) -> bool {
    row_count == 0
}

/// Image-preview load lifecycle. The source key resets it to loading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImagePreviewState {
    #[default]
    Loading,
    Ready,
    Failed,
}

/// Whether the image element remains mounted; failure replaces it with status.
pub fn image_preview_image_visible(state: ImagePreviewState) -> bool {
    state != ImagePreviewState::Failed
}

/// Whether the status overlay is visible; loading and failed both expose `role=status`.
pub fn image_preview_status_visible(state: ImagePreviewState) -> bool {
    state != ImagePreviewState::Ready
}

/// Owner-side read of one long Markdown detail document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetailDocumentRead {
    /// The owner has not started the read yet; the primitive still shows loading.
    Unstarted,
    Loading,
    Ready {
        markdown: Option<String>,
    },
    Error {
        message: String,
    },
}

/// Primitive presentation state of the detail document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetailDocumentState {
    Loading,
    Found { markdown: String },
    None,
    Error { message: String },
}

/// Exact `detailDocumentState` reduction: undefined and in-flight reads are
/// loading; ready splits missing content (`none`) from a found document; error
/// carries the owner's localized message unchanged.
pub fn detail_document_state(read: &DetailDocumentRead) -> DetailDocumentState {
    match read {
        DetailDocumentRead::Ready {
            markdown: Some(markdown),
        } => DetailDocumentState::Found {
            markdown: markdown.clone(),
        },
        DetailDocumentRead::Ready { markdown: None } => DetailDocumentState::None,
        DetailDocumentRead::Error { message } => DetailDocumentState::Error {
            message: message.clone(),
        },
        DetailDocumentRead::Unstarted | DetailDocumentRead::Loading => DetailDocumentState::Loading,
    }
}

/// Detail-document loading body always contains three bars in long/long/short order.
pub const DETAIL_DOCUMENT_SKELETON_ROWS: usize = 3;

/// Connection-recovery indicator visual state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionIndicatorState {
    Disconnected,
    Connecting,
    Recovered,
}

/// Exit fade shared by the connection indicator stylesheet and unmount timer.
pub const CONNECTION_INDICATOR_EXIT_MS: u64 = 150;

/// Rendered connection indicator after one state input. When the input clears,
/// the last visible state remains mounted for the oracle's 150ms fade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionIndicatorDecision {
    pub rendered: Option<ConnectionIndicatorState>,
    pub leaving: bool,
    /// Warning states are one reconnect button; recovery confirmation is a passive status.
    pub passive_status: bool,
    /// Whether the warning control's accessible label names replacing an active attempt.
    pub restart_action_label: bool,
}

/// Reduce the oracle `ConnectionIndicator` visibility machine. `rendered` is
/// the owner's last-rendered value; a cleared input keeps it mounted while
/// `elapsed_since_clear_ms` is below `CONNECTION_INDICATOR_EXIT_MS`.
pub fn derive_connection_indicator(
    requested: Option<ConnectionIndicatorState>,
    rendered: Option<ConnectionIndicatorState>,
    elapsed_since_clear_ms: u64,
) -> ConnectionIndicatorDecision {
    let (rendered, leaving) = if let Some(state) = requested {
        (Some(state), false)
    } else if elapsed_since_clear_ms < CONNECTION_INDICATOR_EXIT_MS {
        (rendered, rendered.is_some())
    } else {
        (None, false)
    };
    ConnectionIndicatorDecision {
        rendered,
        leaving,
        passive_status: rendered == Some(ConnectionIndicatorState::Recovered),
        restart_action_label: rendered == Some(ConnectionIndicatorState::Connecting),
    }
}

/// Visibility of the second and third attempt dots at one point in the 1.5s
/// step-end cycle: first always visible, second from 33.33%, third from 66.66%.
pub fn connection_indicator_dots(elapsed_ms: u64) -> (bool, bool) {
    let position = (elapsed_ms % 1_500) as f32 / 1_500.0;
    (position >= 0.3333, position >= 0.6666)
}

/// Reduced motion removes indicator entrance animation and dot stepping.
pub fn connection_indicator_uses_animation(reduced_motion: bool) -> bool {
    !reduced_motion
}

/// Input-trigger candidate lifecycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TriggerMenuGroupStatus {
    #[default]
    Pending,
    Ready,
}

/// Number of skeleton rows in one trigger-menu group. Pending groups retain
/// rows they already published across query refinements; only an empty pending
/// group falls back to the oracle's two bars.
pub fn trigger_menu_skeleton_rows(status: TriggerMenuGroupStatus, item_count: usize) -> usize {
    if status == TriggerMenuGroupStatus::Pending && item_count == 0 {
        2
    } else {
        0
    }
}

/// Ready empty trigger groups are omitted wholesale rather than rendered as an
/// empty titled section.
pub fn trigger_menu_group_visible(status: TriggerMenuGroupStatus, item_count: usize) -> bool {
    !(status == TriggerMenuGroupStatus::Ready && item_count == 0)
}

/// Popup-select asynchronous lifecycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PopupSelectStatus {
    #[default]
    Pending,
    Ready,
    Failed,
}

/// Popup-select facts needed for status, empty, error, and retry branches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PopupSelectFacts {
    pub status: PopupSelectStatus,
    pub error_present: bool,
    pub submitting: bool,
    pub row_count: usize,
    /// Unfiltered option count; zero means the source itself is empty.
    pub option_count: usize,
    pub search_labels_present: bool,
}

/// Which empty string family the popup status row uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupEmptyCopy {
    DefaultEmpty,
    CustomEmpty,
    CustomNoResults,
}

/// Exact status strip and retry affordance of `PopupSelectView`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PopupSelectDecision {
    pub error_banner_visible: bool,
    pub retry_visible: bool,
    pub loading_status_visible: bool,
    pub applying_status_visible: bool,
    pub empty_status_visible: bool,
    /// Empty-copy branch: default empty before custom labels, empty result with
    /// zero options, otherwise no-results.
    pub empty_copy: Option<PopupEmptyCopy>,
    /// Whether unshifted Tab is allowed to fall through instead of settling a row.
    pub tab_falls_through: bool,
}

/// Resolve popup-select loading/applying/empty/error presentation. The error
/// strip can accompany a ready list; its retry button appears only in the
/// terminal failed status, which is why Tab remains browser-reachable there.
pub fn derive_popup_select(facts: &PopupSelectFacts) -> PopupSelectDecision {
    let empty_status_visible = facts.status == PopupSelectStatus::Ready && facts.row_count == 0;
    let empty_copy = if empty_status_visible {
        Some(if !facts.search_labels_present {
            PopupEmptyCopy::DefaultEmpty
        } else if facts.option_count == 0 {
            PopupEmptyCopy::CustomEmpty
        } else {
            PopupEmptyCopy::CustomNoResults
        })
    } else {
        None
    };
    PopupSelectDecision {
        error_banner_visible: facts.error_present,
        retry_visible: facts.error_present && facts.status == PopupSelectStatus::Failed,
        loading_status_visible: facts.status == PopupSelectStatus::Pending,
        applying_status_visible: facts.submitting,
        empty_status_visible,
        empty_copy,
        tab_falls_through: facts.status != PopupSelectStatus::Ready || facts.row_count == 0,
    }
}

/// Retry is admitted only for an open shell in the terminal failed options load.
pub fn popup_retry_admitted(open: bool, status: PopupSelectStatus) -> bool {
    open && status == PopupSelectStatus::Failed
}

/// Applying a popup retry publishes pending and clears the prior error before
/// the replacement fetch settles; active row/search survive exactly as stored.
pub fn popup_retry_transition(
    open: bool,
    status: PopupSelectStatus,
) -> Option<(PopupSelectStatus, bool)> {
    popup_retry_admitted(open, status).then_some((PopupSelectStatus::Pending, false))
}

/// Directory-browser timing contracts.
pub const DIRECTORY_SLOW_SCAN_DELAY_MS: u64 = 300;
pub const DIRECTORY_PARENT_LEG_WAIT_MS: u64 = 200;
pub const DIRECTORY_DRAFT_PREVIEW_DEBOUNCE_MS: u64 = 250;

/// The floating loading pill appears only after a scan outlives its silence
/// window; a fast scan swaps the stale panes without an intermediate status.
pub fn directory_slow_scan_visible(loading: bool, elapsed_ms: u64) -> bool {
    loading && elapsed_ms >= DIRECTORY_SLOW_SCAN_DELAY_MS
}

/// Prefer a Host business message carried as an RPC error over generic Error
/// text, matching `failureText` in the directory browser.
pub fn directory_failure_text(remote: Option<&RemoteFailure>, fallback_message: &str) -> String {
    remote
        .map(|failure| failure.message.clone())
        .unwrap_or_else(|| fallback_message.to_owned())
}

/// Upload display state resolved by the attachment owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentUploadStatus {
    Uploading,
    Ready,
    Error,
}

/// File-card visual state. A missing upload projection is uploading, exactly
/// as `ComposerAttachments` treats the optimistic pending file.
pub fn attachment_file_card_state(
    status: Option<AttachmentUploadStatus>,
) -> AttachmentUploadStatus {
    status.unwrap_or(AttachmentUploadStatus::Uploading)
}

/// Only the terminal error card turns its body into the retry control.
pub fn attachment_file_card_retryable(status: AttachmentUploadStatus) -> bool {
    status == AttachmentUploadStatus::Error
}

/// Clamp one upload progress fraction into the rendered width contract.
pub fn upload_progress_percent(progress: Option<f32>) -> Option<f32> {
    progress.map(|value| value.clamp(0.0, 1.0) * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::Locale;

    fn catalog() -> MessageCatalog {
        MessageCatalog::new(Locale::En)
    }

    #[test]
    fn workspace_picker_loading_empty_and_retry_branches_match_oracle() {
        let pending = WorkspacePickerFacts {
            open: true,
            pin_add: false,
            add_entry_count: 2,
            add_only: false,
            workspace_phase: WorkspaceListPhase::Pending,
            flow_busy: false,
            flow_available: true,
        };
        let decision = derive_workspace_picker(&pending);
        assert!(decision.menu_open);
        assert!(decision.loading_visible);
        assert!(!decision.auto_open_directory_flow);

        let one = WorkspacePickerFacts {
            add_entry_count: 1,
            workspace_phase: WorkspaceListPhase::Ready,
            ..pending.clone()
        };
        let decision = derive_workspace_picker(&one);
        assert!(!decision.menu_open);
        assert!(!decision.loading_visible);
        assert!(decision.auto_open_directory_flow);
        assert!(decision.retry_enabled);

        let empty = WorkspacePickerFacts {
            add_entry_count: 0,
            ..one
        };
        assert!(derive_workspace_picker(&empty).menu_is_empty);
    }

    #[test]
    fn hero_chip_bridge_disappears_when_workspace_list_is_ready() {
        let facts = HeroWorkspaceFacts {
            session_id: Some("s".into()),
            cwd: Some("/tmp/project".into()),
            workspaces_ready: false,
            workspaces: vec![],
            pending_workspace_id: None,
        };
        assert_eq!(
            hero_workspace_chip_title(&facts, "Default workspace"),
            Some("project".into())
        );
        let ready = HeroWorkspaceFacts {
            workspaces_ready: true,
            ..facts
        };
        assert_eq!(hero_workspace_chip_title(&ready, "Default workspace"), None);
    }

    #[test]
    fn default_workspace_title_and_inert_posture_are_exact() {
        assert_eq!(
            workspace_display_title(DEFAULT_WORKSPACE_DIRECTORY, "Default workspace"),
            "Default workspace"
        );
        assert_eq!(
            workspace_display_title("typed", "Default workspace"),
            "typed"
        );
        assert!(hero_composer_is_workspace_inert(false, true, false));
        assert!(hero_composer_is_workspace_inert(true, true, false));
        assert!(!hero_composer_is_workspace_inert(true, true, true));
    }

    #[test]
    fn search_pending_uses_two_or_one_skeletons_and_never_stale_rows() {
        assert_eq!(search_skeleton_rows(true, 0), 2);
        assert_eq!(search_skeleton_rows(true, 3), 1);
        assert_eq!(search_skeleton_rows(false, 0), 0);
        assert!(search_empty_visible(false, 0));
        assert!(!search_empty_visible(true, 0));
        let state = RemoteSearchState {
            query: "old".to_owned(),
            status: RemoteSearchStatus::Ready,
            items: vec!["row"],
            has_more: true,
        };
        assert_eq!(
            effective_remote_search(&state, "new"),
            (RemoteSearchStatus::Loading, &[][..], false)
        );
    }

    #[test]
    fn toast_lifecycle_matches_hold_then_fade_contract() {
        assert_eq!(
            toast_phase_at(0, TOAST_HOLD_MS_DEFAULT),
            ToastPhase::Entering
        );
        assert_eq!(
            toast_phase_at(160, TOAST_HOLD_MS_DEFAULT),
            ToastPhase::Holding
        );
        assert_eq!(
            toast_phase_at(3_000, TOAST_HOLD_MS_DEFAULT),
            ToastPhase::Fading
        );
        assert_eq!(
            toast_phase_at(4_000, TOAST_HOLD_MS_DEFAULT),
            ToastPhase::Done
        );
        assert!(!toast_uses_slide_in(true));
    }

    #[test]
    fn attachment_rejection_copy_interpolates_limits_and_falls_back() {
        let catalog = catalog();
        let limits = ImageAttachmentLimits {
            max_image_bytes: 10 * 1024 * 1024,
            max_images_per_message: 4,
            max_message_image_bytes: 25 * 1024 * 1024 / 10,
            max_image_pixels: 1,
            max_image_dimension: 8192,
            media_types: vec![],
        };
        assert_eq!(
            attachment_error_text(&catalog, "IMAGE_DIMENSION_TOO_LARGE", Some(&limits)),
            catalog.text_with(
                ns::CONVERSATION,
                "image.dimensionTooLarge",
                &[("size", "8192")]
            )
        );
        assert_eq!(image_size_text(10 * 1024 * 1024), "10MB");
        assert_eq!(image_size_text(25 * 1024 * 1024 / 10), "2.5MB");
        assert_eq!(
            attachment_error_text(&catalog, "UNRECOGNIZED", Some(&limits)),
            catalog.text_with(
                ns::CONVERSATION,
                "image.sendFailed",
                &[("reason", "UNRECOGNIZED")]
            )
        );
    }

    #[test]
    fn prompt_error_copy_preserves_writer_attachment_and_diagnostic_branches() {
        let catalog = catalog();
        assert_eq!(
            prompt_error_toast_text(&catalog, "session/writer-held", "held", None, None),
            catalog.text(ns::CONVERSATION, "error.sessionInUse")
        );
        assert_eq!(
            prompt_error_toast_text(&catalog, "provider/failure", "boom", None, None),
            "boom (provider/failure)"
        );
    }

    #[test]
    fn continuation_retry_admission_is_the_complete_oracle_gate() {
        let facts = ContinuationRetryFacts {
            projection_seq: Some(7),
            button_failure_seq: 7,
            running: false,
            removed: false,
            history_open: true,
            subagent: false,
            submission_pending: false,
            input_phase: InputPhase::Plain,
            draft: String::new(),
            attachment_count: 0,
            next_turn_count: 0,
            pending_user_input: false,
            composer_blocked: false,
        };
        assert!(continuation_retry_admitted(&facts));
        for mutate in [
            (|f: &mut ContinuationRetryFacts| f.projection_seq = Some(8))
                as fn(&mut ContinuationRetryFacts),
            |f| f.running = true,
            |f| f.history_open = false,
            |f| f.input_phase = InputPhase::Sending,
            |f| f.draft = "x".into(),
            |f| f.attachment_count = 1,
            |f| f.next_turn_count = 1,
            |f| f.pending_user_input = true,
            |f| f.composer_blocked = true,
        ] {
            let mut changed = facts.clone();
            mutate(&mut changed);
            assert!(!continuation_retry_admitted(&changed));
        }
    }

    #[test]
    fn trigger_menu_empty_pending_groups_use_exact_skeleton_branch() {
        assert_eq!(
            trigger_menu_skeleton_rows(TriggerMenuGroupStatus::Pending, 0),
            2
        );
        assert_eq!(
            trigger_menu_skeleton_rows(TriggerMenuGroupStatus::Pending, 3),
            0
        );
        assert_eq!(
            trigger_menu_skeleton_rows(TriggerMenuGroupStatus::Ready, 0),
            0
        );
        assert!(!trigger_menu_group_visible(
            TriggerMenuGroupStatus::Ready,
            0
        ));
        assert!(trigger_menu_group_visible(
            TriggerMenuGroupStatus::Pending,
            0
        ));
    }

    #[test]
    fn popup_select_error_retry_status_empty_and_tab_branches_are_exact() {
        let failed = PopupSelectFacts {
            status: PopupSelectStatus::Failed,
            error_present: true,
            submitting: false,
            row_count: 0,
            option_count: 0,
            search_labels_present: false,
        };
        let decision = derive_popup_select(&failed);
        assert!(decision.error_banner_visible);
        assert!(decision.retry_visible);
        assert!(decision.tab_falls_through);
        assert!(!decision.empty_status_visible);

        let empty_ready = PopupSelectFacts {
            status: PopupSelectStatus::Ready,
            error_present: false,
            ..failed
        };
        assert_eq!(
            derive_popup_select(&empty_ready).empty_copy,
            Some(PopupEmptyCopy::DefaultEmpty)
        );
        let custom_filtered = PopupSelectFacts {
            search_labels_present: true,
            option_count: 2,
            ..empty_ready
        };
        assert_eq!(
            derive_popup_select(&custom_filtered).empty_copy,
            Some(PopupEmptyCopy::CustomNoResults)
        );

        let rows = PopupSelectFacts {
            row_count: 2,
            ..empty_ready
        };
        assert!(!derive_popup_select(&rows).tab_falls_through);
    }

    #[test]
    fn directory_and_attachment_state_helpers_match_oracle_contracts() {
        assert!(!directory_slow_scan_visible(true, 299));
        assert!(directory_slow_scan_visible(true, 300));
        assert!(!directory_slow_scan_visible(false, 1_000));
        let failure = RemoteFailure {
            code: "rpc".into(),
            message: "host says no".into(),
            details: None,
        };
        assert_eq!(
            directory_failure_text(Some(&failure), "fallback"),
            "host says no"
        );
        assert_eq!(directory_failure_text(None, "fallback"), "fallback");
        assert_eq!(
            attachment_file_card_state(None),
            AttachmentUploadStatus::Uploading
        );
        assert!(attachment_file_card_retryable(
            AttachmentUploadStatus::Error
        ));
        assert_eq!(upload_progress_percent(Some(1.5)), Some(100.0));
        assert_eq!(upload_progress_percent(Some(-0.5)), Some(0.0));
    }

    #[test]
    fn connection_indicator_exit_retry_and_dot_timing_are_exact() {
        let disconnected =
            derive_connection_indicator(Some(ConnectionIndicatorState::Disconnected), None, 0);
        assert_eq!(
            disconnected.rendered,
            Some(ConnectionIndicatorState::Disconnected)
        );
        assert!(!disconnected.passive_status);
        assert!(!disconnected.restart_action_label);

        let connecting = derive_connection_indicator(
            Some(ConnectionIndicatorState::Connecting),
            disconnected.rendered,
            0,
        );
        assert!(connecting.restart_action_label);
        assert!(!connecting.passive_status);

        let leaving = derive_connection_indicator(None, connecting.rendered, 149);
        assert_eq!(leaving.rendered, Some(ConnectionIndicatorState::Connecting));
        assert!(leaving.leaving);
        assert_eq!(
            derive_connection_indicator(None, connecting.rendered, 150).rendered,
            None
        );

        assert_eq!(connection_indicator_dots(0), (false, false));
        assert_eq!(connection_indicator_dots(500), (true, false));
        assert_eq!(connection_indicator_dots(1_000), (true, true));
        assert_eq!(connection_indicator_dots(1_499), (true, true));
        assert!(!connection_indicator_uses_animation(true));
    }

    #[test]
    fn detail_document_read_reduces_loading_none_found_and_error_exactly() {
        assert_eq!(
            detail_document_state(&DetailDocumentRead::Unstarted),
            DetailDocumentState::Loading
        );
        assert_eq!(
            detail_document_state(&DetailDocumentRead::Loading),
            DetailDocumentState::Loading
        );
        assert_eq!(
            detail_document_state(&DetailDocumentRead::Ready { markdown: None }),
            DetailDocumentState::None
        );
        assert_eq!(
            detail_document_state(&DetailDocumentRead::Ready {
                markdown: Some("# Doc".into())
            }),
            DetailDocumentState::Found {
                markdown: "# Doc".into()
            }
        );
        assert_eq!(
            detail_document_state(&DetailDocumentRead::Error {
                message: "read failed".into()
            }),
            DetailDocumentState::Error {
                message: "read failed".into()
            }
        );
        assert_eq!(DETAIL_DOCUMENT_SKELETON_ROWS, 3);
    }

    #[test]
    fn primitive_terminal_search_web_and_image_empty_error_branches_are_exact() {
        assert_eq!(
            terminal_status_branch(&TerminalSettledStatus::Unknown),
            TerminalStatusBranch::Clean
        );
        assert_eq!(
            terminal_status_branch(&TerminalSettledStatus::ExitCode(0)),
            TerminalStatusBranch::Clean
        );
        assert_eq!(
            terminal_status_branch(&TerminalSettledStatus::NoExitCode),
            TerminalStatusBranch::NoExitCode
        );
        assert_eq!(
            terminal_status_branch(&TerminalSettledStatus::ExitCode(2)),
            TerminalStatusBranch::ExitCode
        );
        assert_eq!(
            terminal_status_branch(&TerminalSettledStatus::Signal("TERM".into())),
            TerminalStatusBranch::Signal
        );
        assert_eq!(
            terminal_run_state(true, &TerminalSettledStatus::Unknown),
            PrimitiveStateDot::Ongoing
        );
        assert_eq!(
            terminal_run_state(false, &TerminalSettledStatus::Unknown),
            PrimitiveStateDot::Done
        );
        assert_eq!(
            terminal_run_state(false, &TerminalSettledStatus::NoExitCode),
            PrimitiveStateDot::Error
        );
        assert!(terminal_empty_row_visible(false, false, true));
        assert!(!terminal_empty_row_visible(false, true, true));
        assert!(terminal_copy_visible(false, false, false, false));
        assert!(!terminal_copy_visible(false, false, false, true));
        assert!(terminal_copy_visible(true, true, true, true));
        assert!(web_search_empty(None, 0));
        assert!(web_search_empty(Some(""), 0));
        assert!(!web_search_empty(Some("answer"), 0));
        assert!(!web_search_empty(None, 1));
        assert!(search_block_empty(0));
        assert!(!search_block_empty(1));
        assert!(image_preview_image_visible(ImagePreviewState::Loading));
        assert!(!image_preview_image_visible(ImagePreviewState::Failed));
        assert!(image_preview_status_visible(ImagePreviewState::Failed));
        assert!(!image_preview_status_visible(ImagePreviewState::Ready));
    }

    #[test]
    fn workspace_search_query_sanitizes_nul_and_utf16_cap_without_splitting_pairs() {
        assert_eq!(sanitize_workspace_search_query("a\0b"), "ab");
        assert_eq!(sanitize_workspace_search_query("abc").len(), 3);
        let ascii = "a".repeat(600);
        assert_eq!(
            sanitize_workspace_search_query(&ascii)
                .encode_utf16()
                .count(),
            500
        );
        let mut split = "a".repeat(499);
        split.push('😀');
        split.push_str("tail");
        let sanitized = sanitize_workspace_search_query(&split);
        assert_eq!(sanitized.encode_utf16().count(), 499);
        assert!(!sanitized.contains('😀'));
        assert_eq!(normalized_workspace_search_query("  abc\0  "), "abc");
    }

    #[test]
    fn workspace_adoption_error_retry_flow_and_menu_empty_branch_are_exact() {
        let failure = workspace_adoption_settled(WorkspaceAdoptionOutcome::Failure {
            message: "denied".into(),
        });
        assert!(!failure.flow_open);
        assert!(failure.error_open);
        assert_eq!(failure.modal_error.as_deref(), Some("denied"));
        assert_eq!(failure.picked_workspace_id, None);
        let success = workspace_adoption_settled(WorkspaceAdoptionOutcome::Success {
            workspace_id: "w".into(),
        });
        assert!(!success.error_open);
        assert_eq!(success.picked_workspace_id.as_deref(), Some("w"));
        assert!(!workspace_directory_flow_open(true, false));
        assert!(workspace_directory_flow_open(true, true));
        assert!(!workspace_directory_flow_open(false, true));
        assert!(menu_search_empty_visible(true, 0));
        assert!(!menu_search_empty_visible(true, 1));
        assert!(!menu_search_empty_visible(false, 0));
        assert_eq!(VISIBLE_WORKSPACE_ROWS, 6);
    }

    #[test]
    fn popup_retry_only_failed_open_shell_returns_to_pending_without_error() {
        assert_eq!(
            popup_retry_transition(true, PopupSelectStatus::Failed),
            Some((PopupSelectStatus::Pending, false))
        );
        assert_eq!(popup_retry_transition(true, PopupSelectStatus::Ready), None);
        assert_eq!(
            popup_retry_transition(false, PopupSelectStatus::Failed),
            None
        );
        assert!(popup_retry_admitted(true, PopupSelectStatus::Failed));
    }
}
