//! Native GPUI shell for DeepSeek Harness: AppFrame columns, sidebar, conversation and composer.

mod launch;
mod model_picker;
mod models_settings;
mod plugin_manager;
mod qr;
mod remote;
mod resilience;
mod settings_integrations;
mod shortcuts;
mod stop_sequence;
mod terminal;
mod workspace_files;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use async_trait::async_trait;
use dsh_api_session_controller::units::u003::{
    self as api, BeginSubmissionInput, ClientSessions, PromptMode, SessionReference, SessionTarget,
};
use dsh_api_session_controller::units::u010b::select_session_directory;
use dsh_api_terminal_controller::units::u004b::signal::CancelToken as TerminalCancelToken;
use dsh_api_terminal_controller::units::u004b::types::{
    TerminalParty as HostTerminalParty, TerminalProcessState as HostTerminalProcessState,
    TerminalSandboxMode as HostSandboxMode, TerminalShell as HostTerminalShell, WebTerminalInfo,
};
use dsh_api_terminal_controller::units::u004c::client::{ClientTerminals, TerminalOpenTab};
use dsh_api_terminal_controller::units::u004c::model::TerminalView;
use dsh_api_terminal_controller::units::u004c::roster::TerminalRosterWatch;
use dsh_api_terminal_controller::units::u004c::storage::KeyValueStorage as TerminalKeyValueStorage;
use dsh_api_workspace_controller::units::u005a::{
    self as workspace_api, ClientWorkspaceModel, WorkspaceListPhase,
};
use dsh_client_central_workflows::{
    CentralConversationEngine, CentralEvent, CentralWorkflowEffects, DefinitionRegistry,
    register_central_definitions,
};
use dsh_client_file_upload::units::u167a::client::{
    FileUploadRemoteFacade, FileUploadRuntime, ReqwestUploadTransport, UploadData,
};
use dsh_client_file_upload::units::u167a::error::{
    CancellationToken as UploadCancellationToken, RemoteError as UploadRemoteError,
    RemoteResult as UploadRemoteResult, StoreFailure as UploadStoreFailure,
};
use dsh_client_file_upload::units::u167a::types::{
    EncodedFileUploadRequest, FileUploadValue, FileUploadValue as UploadFileReceipt,
    ImageMediaType as UploadImageMediaType, SessionId as UploadSessionId,
};
use dsh_client_remote_connection::units::u134a::{PairingDecision, PairingRequestsValue};
use dsh_client_remote_connection::units::u134c::{
    self as remote_connection, ConnectionNoticeModel, RemoteConnectionComposition,
    RemoteConnectionFailure, RemoteConnectionPhase, RemoteOutcome,
};
use dsh_client_shortcuts::units::u144a::{
    ShortcutCommandId, ShortcutContext, ShortcutDispatch, ShortcutRegion, ShortcutSource,
    gesture_from_native_input,
};
use dsh_client_store::units::u139b::{
    FlushMode, KeyValueStorage as StoreKeyValueStorage, ObservableSnapshot, Persistence,
    SnapshotStore,
};
use dsh_client_ui_account_notifications::units::u140a::{
    self as account_notifications, ABSENT_POLL_INTERVAL_MS, AccountNotificationBatch,
    AccountNotificationEvent, AccountNotificationId, NoticeStack, NoticeSubscription,
    NotificationClient, NotificationLifecycle, NotificationRemote, account_ui_changed,
    account_ui_refreshed, create_notification_client, locale_changed, notice_interaction,
    notification_plugin_disposed,
};
use dsh_client_ui_action_cards::units::u142a::lookup as action_cards_copy;
use dsh_client_ui_agent_preset::units::u154a::{
    AgentPresetCopy, AgentPresetSeatView, AgentPresetSectionView, SeatActions, SectionActions,
    create_plugin_menu_item as agent_preset_create_plugin_menu_item,
    header_label as agent_preset_header_label,
};
use dsh_client_ui_agent_preset::units::u154b::{
    AGENT_PRESET_SETTINGS_NS, AgentPresetApplyOutcome, AgentPresetSeatController,
    AgentPresetSectionController, AgentPresetSettingsController, ConfigFormStatus,
    PresetFormSnapshot, SnapshotStore as AgentPresetSnapshotStore,
    seat_store::{AgentPresetStage, SeatSession, SharedStage},
};
use dsh_client_ui_attachment::units::u146a::{
    Attachment, AttachmentEvent, AttachmentView, Presentation as AttachmentPresentation, Upload,
};
use dsh_client_ui_chat::browser::{
    BrowserEvent, BrowserTranscriptAssembler, BrowserTranscriptRow, BrowserTranscriptSnapshot,
};
use dsh_client_ui_chat::units::u115a::compaction::{
    CompactionCancellation, CompactionEventRecord, CompactionEventsFailure,
    CompactionInteractionState, CompactionPreviewBackend, CompactionSessionAddress,
    SubagentSessionAddress, open_compaction_summary,
};
use dsh_client_ui_chat::units::u115a::format::format_run_duration;
use dsh_client_ui_chat::units::u115a::locale::t as chat_t;
use dsh_client_ui_chat::units::u115a::settings::{
    CollapseTiming, FoldedReplies, LinkOpening, PerformanceUsageMode, TranscriptViewMode,
};
use dsh_client_ui_chat::units::u115a::stats_pills::{
    self as stats_pills, ComposerStatsOpen, SESSION_STATS_KEY, SessionStatsWireProjection,
    StatPillModel, StatsPillDispatch, TOKEN_USAGE_KEY, TokenUsageWireProjection, WindowStats,
    activity_pill_model, apply_stats_pill_gesture, decode_session_stats, decode_token_usage,
    derive_stats_from_browser_rows, derive_stats_from_conversation_nodes, session_stats_projection,
    stats_pills_dock_slot_renderer, token_usage_projection, usage_pill_model,
};
use dsh_client_ui_chat::units::u115a::transcript::{
    CompactionRowBinding, ProcessRowInteraction, Row, SystemPromptInteraction, TurnTailInteraction,
    browser_rows_tail_within, enforce_row_budget, merge_turn_tail_rows,
    render_row_with_interactions, retain_rows_tail_within, scale_turn_tail_rows_for_browser,
};
use dsh_client_ui_chat::units::u116b::usage::{
    TurnUsageDispatch, TurnUsageGesture, TurnUsageToggleSuppressions, apply_turn_usage_gesture,
};
use dsh_client_ui_chat::units::u116c::framework::{SessionEventLikeRef, SurfaceOp};
use dsh_client_ui_chat::units::u116c::turn_tail::transcript_tail_rows;
use dsh_client_ui_chat::units::u116d::transcript_view_row::{
    TranscriptPreferenceSelection, TranscriptViewRowView,
};
use dsh_client_ui_chat::units::u120a::{
    builtin_composer_dock_entries, fork_at_plan, resolve_composer_dock_entries,
};
use dsh_client_ui_chat::units::u126a::{LIVE_RUN_CLOCK_INTERVAL_MS, render_running_status};
use dsh_client_ui_conversation::units::u117a::assembler::{
    ConversationAssembler, ConversationSnapshot, Event,
};
use dsh_client_ui_conversation::units::u117a::records::{ConversationNode, content_text};
use dsh_client_ui_conversation::units::u117a::{CommandClaim, InputPhase, InputSubmitMode};
use dsh_client_ui_conversation::units::u117b::view_binding::{
    ComposerSubmitGesture, resolve_submit_mode,
};
use dsh_client_ui_conversation::units::u117c::{
    ContextBreakdown, ContextMeterDispatch, ContextMeterGesture, ContextMeterState,
    ContextPressureProjection, HeroGesture, PopoverViewport, render_context_meter,
    render_workspace_chip,
};
use dsh_client_ui_conversation::units::u119a::slots::{
    ComposerAttachment, DraftFile, DraftFileUpload, DraftFileUploads,
};
use dsh_client_ui_conversation::units::u119a::{
    ConversationController, FileUploadProvider, UploadCancellation, UploadFailure, UploadOutcome,
};
use dsh_client_ui_conversation::units::u119c::{
    InputBar, InputBarEvent, InputBarFacts, InputBarProps, InputBarSlot, InputBarVariant,
    IntakeFile, derive_input_bar, intake_rejection,
};
use dsh_client_ui_conversation::units::u121b::hub::{HubQueuedMessage, decode_inbox_projection};
use dsh_client_ui_conversation::units::u121c::{
    CONTEXT_BREAKDOWN_KEY, CONTEXT_PRESSURE_KEY, decode_context_breakdown, decode_context_pressure,
};
use dsh_client_ui_conversation::units::u125b::{CommandChipProps, EnterBehaviorRow, command_chip};
use dsh_client_ui_directory_picker_native::units::u134c::LocalDirectoryPicker;
use dsh_client_ui_entry_customization::units::u139c::{
    self as entry_customization, Entry as SidebarMenuEntry, EntryFocusHandles, EntryIconRequest,
    EntryMenuFocusHandles, Region as EntryRegion,
};
use dsh_client_ui_input_trigger::units::u141b::{GuardTier, TriggerGuard, detect_trigger};
use dsh_client_ui_model_selection::units::u142b::{
    DirectoryStatus as ModelDirectoryStatus, ModelCatalog, ModelDirectoryState, ModelSelection,
    model_selection_projection_from_json,
};
use dsh_client_ui_open_in_app::units::u169a::{
    applications::app_label_key,
    locales::message as open_in_app_message,
    open_toast::OpenInAppToastSource,
    outcome::{OpenInAppOutcome, OpenInAppPathFailure},
    view::{
        Execute, OpenTargetApplication, OpenTargetButton, OpenTargetKind, OpenTargetOperation,
        OpenTargetSpec, Report, toast::OpenInAppToast,
    },
};
use dsh_client_ui_permission_presets::units::u147b::copy as permission_copy;
use dsh_client_ui_permission_presets::units::u147b::{
    self as permission_domain, Directory as PermissionDirectory, Mutation as PermissionMutation,
    Picker as PermissionPicker, Preset as PermissionPreset, Surface as PermissionSurface,
};
use dsh_client_ui_plugin_manager::units::u153b::presentation::translate as plugin_copy;
use dsh_client_ui_primitives::units::u129a::FileTypeIcon;
use dsh_client_ui_primitives::units::u131b::controls::{
    StateDotAppearance, StateDotState, state_dot,
};
use dsh_client_ui_primitives::units::u146c::shortcut_keys as render_shortcut_keys;
use dsh_client_ui_reference::units::u147c::{
    CandidateKind as ReferenceCandidateKind, CandidateRow as ReferenceCandidateRow,
    FileCandidateInput, Kind as ReferenceKind, RowIcon as ReferenceRowIcon, SessionCandidateInput,
    Translator as ReferenceTranslator, absolute_mention, crumbs_for, file_candidate,
    format_mention, next_mention, parse_candidate, session_candidate,
};
use dsh_client_ui_schedule::units::u148a::copy::ScheduleCopy;
use dsh_client_ui_schedule::units::u148d::TaskManagerCopy;
use dsh_client_ui_schedule::units::u149a::{StatusFilter, render_task_manager_list};
use dsh_client_ui_session_panel::units::u126b::{
    ENVIRONMENT_SECTION_ID, SessionPanelSectionEntry, SessionPanelState, SessionPanelVisibility,
    copy_for_locale as session_panel_copy, presentation_of as session_panel_presentation_of,
    project_row as session_panel_project_row, session_panel, session_panel_toggle,
};
use dsh_client_ui_settings_account::units::u152b::{
    AccountUi, Balance as AccountBalanceUi, Command as AccountCommand,
    Identity as AccountIdentityUi, Phase as AccountPhaseUi, Profile as AccountProfileUi,
    Query as AccountQuery, SignOutImpact, Wallet as AccountWalletUi,
};
use dsh_client_ui_settings_account::units::u152c::links::{
    ContactConfig, ContactContext, authorize_url_with_theme, contact_url,
};
use dsh_client_ui_settings_account::units::u152c::locales::copy as account_copy;
use dsh_client_ui_settings_general::units::u158a::types::{
    BridgeReply, DesktopChannelBridge, DesktopChannelState, DesktopUpdateBridge,
    DesktopUpdatePhase, DesktopUpdatePresentation, Unsubscribe,
};
use dsh_client_ui_settings_general::units::u158a::{
    self as settings_shell, ConnectionIndicatorState, DesktopUpdateView, SettingsDocumentState,
    SettingsSectionRow, SettingsShellState, SettingsShortcutPresentation,
};
use dsh_client_ui_settings_general::units::u158b::commands::settings_open_shortcut;
use dsh_client_ui_settings_general::units::u158b::views::render_host_release_prompt as render_host_release_change_prompt;
use dsh_client_ui_settings_general::units::u158b::{
    self as desktop_shell, ChannelNoticeOutcome, DesktopChannelFileBridge, DesktopChannelSource,
    DesktopUpdateSource, client_build_version,
};
use dsh_client_ui_settings_general::units::u158b::{
    HostReleaseTracker, WebBootRelease, host_release_from_index_html,
};
use dsh_client_ui_settings_general::units::u158b::{
    SettingsSectionContribution, SettingsSectionFactory, SettingsSectionLabel,
    SettingsSectionRegistration, SettingsSectionRegistry,
};
use dsh_client_ui_settings_general::units::u158b::{
    composition as settings_composition,
    views::{SettingsPanelFocus, render_settings_panel},
};
use dsh_client_ui_settings_models::units::u155b::{
    CredentialOnboardingHost, DeepSeekOnboardingDialog, ModelsCopy, ModelsReply,
    OfficialCredentialTarget, OnboardingComplete,
};
use dsh_client_ui_settings_models::units::u155c::{
    self as models_join, ModelsSettingsStore, ModelsStatus, WELCOME_NOTICE_ACK_FIELD,
    WELCOME_NOTICE_SETTINGS_NAMESPACE, WELCOME_NOTICE_VERSION, WelcomeNotice, WelcomeNoticeStore,
    WelcomeOverlay, WelcomeScopeSnapshot, WelcomeSettingsScope,
};
use dsh_client_ui_settings_session_log::units::u152c::locales::copy as session_log_copy;
use dsh_client_ui_shortcuts::units::u142c::{
    self as shortcut_ui, ReferenceView, Write as ShortcutWrite, gpui_key_identity,
};
use dsh_client_ui_sidebar::units::u168a::{
    self as sidebar_shell, SidebarAction, SidebarPanelMetadata, SidebarState,
};
use dsh_client_ui_sidebar::units::u168b::official_entry;
use dsh_client_ui_sidebar_browser::units::u169b::{
    BrowserController, BrowserState, BrowserTabView, SharedBrowserStore,
};
use dsh_client_ui_sidebar_documentpreview::units::u164a::{
    document::basename_of,
    face::document_content,
    model::ExcelLimits,
    registry::{
        DocumentLoadMode, DocumentPreviewDefinition, builtin_document_previews,
        matching_document_previews,
    },
    store::{DocumentFileBytes, RemoteFailure, TextPage, TextTabState},
    view::{
        DocumentData, DocumentPreview, DocumentPreviewEvent, DocumentPreviewSnapshot,
        derive_document_data,
    },
    zoom::ZoomPreference,
};
use dsh_client_ui_sidebar_files::units::u162a::{
    EntryKind as FileEntryKind, FilesController, FilesNavigatorEvent, FilesNavigatorView,
    WorkspaceEntry, files_copy,
};
use dsh_client_ui_sidebar_files::units::u162c::default_search_preferences;
use dsh_client_ui_sidebar_right::units::u161a::{
    SidebarPaneKind, SidebarPaneState, SidebarRightController, SidebarRightLayout,
    SidebarRightView, SidebarTabState, clamp_floating_position, clamp_split_ratio, close_tab,
    float_tab, occurrence_key, open_tab, sidebar_copy,
};
use dsh_client_ui_sidebar_terminal::units::u168c::{
    TerminalPhase, TerminalProcessState, TerminalStatus, fit_grid, rename_commit,
    status_locale_key, terminal_copy, terminal_cursor_colors, terminal_row_styled_text,
    terminal_row_window, terminal_status, terminal_visible_rows,
};
use dsh_client_ui_skill::units::u154c::locales::{SkillKey, message as skill_message};
use dsh_client_ui_skill::units::u154c::row::{
    ResultBlock as SkillResultBlock, SkillCall, SkillRow, ToolError as SkillToolError,
};
use dsh_client_ui_subagent::units::u156a::{
    Activity as SubagentActivity, CatalogActions, CatalogRow as SubagentCatalogRow,
    Catalogs as SubagentCatalogs, FormatStatus as SubagentFormatStatus,
    ProjectionState as SubagentProjectionState, SessionOrigin as SubagentSessionOrigin,
    SessionSummary as SubagentPanelSessionSummary, SubagentCatalogSnapshot, SubagentCopy,
    SubagentMode, SubagentsSectionView, Summaries as SubagentSummaries,
};
use dsh_client_ui_theme::units::u138a::{FontRole, ThemeRuntime, ThemeSettings, ThemeSnapshot};
use dsh_client_ui_theme::units::u138b::{
    AppearanceRow as ThemeAppearanceRow, FontSettingsGroup,
    shortcuts::{Gesture as FontSizeGesture, match_font_size_gesture},
};
use dsh_client_ui_trajectory::units::u132a::event_projection::AssistantBlock as TrajectoryAssistantBlock;
use dsh_client_ui_trajectory::units::u132a::facade::{
    AssistantMessageNode, AssistantTiming, ConversationLocation as TrajectoryConversationLocation,
    ConversationNode as TrajectoryConversationNode, InputNode, InputNodeKind, PartialAssistant,
    RunningToolCall, RunningToolCallPhase, ToolCallRef, ToolError as TrajectoryToolError,
    ToolResultNode, TrajectoryLayoutInput,
};
use dsh_client_ui_trajectory::units::u132a::layout::derive_trajectory_layout;
use dsh_client_ui_trajectory::units::u132a::{
    TrajectoryLocale, Translator as TrajectoryTranslator,
};
use dsh_client_ui_trajectory::units::u136b::{
    TrajectoryTable, TrajectoryTableEvent, TrajectoryTableSnapshot,
};
use dsh_client_ui_workflow_run::units::u156c::{SessionId, SubagentAddress, WorkflowRunPanel};
use dsh_client_ui_workspace::units::u163a::locales::workspace_copy;
use dsh_client_ui_workspace::units::u163a::model as ui_workspace_model;
use dsh_client_ui_workspace::units::u163a::stores::{
    SessionGroupBy, WorkspaceViewStore, pin_order_accounts, pin_order_source,
};
use dsh_client_ui_workspace::units::u163a::tree::{ArchivedFilter, SessionOrderBy};
use dsh_client_ui_workspace::units::u163a::{
    WorkspaceChoice, WorkspacePicker, WorkspacePickerEvent,
};
use dsh_client_ui_workspace::units::u163b::contract::{
    RowToast, SessionArchiveConfirmRequest, SessionRenameTarget, ToastActionId,
    WorkspaceActionKind, WorkspaceActionRequest,
};
use dsh_client_ui_workspace::units::u163b::{WorkspaceDialogEvent, WorkspaceDialogsView};
use dsh_client_ui_workspace::units::u163c::{
    ArchiveConfirmEvent, SessionArchiveConfirmView, SessionRenameEvent, SessionRenameView,
    WorkspaceToastEvent, WorkspaceToastView,
};
use dsh_client_ui_workspace::units::u165c::ordering::{
    OrderingInputs, active_session_orders, ordered_flat_sessions, ordered_ungrouped_sessions,
    ordered_workspace_sessions, ungrouped_member_ids,
};
use dsh_client_ui_workspace::units::u165c::{
    BrowserSnapshot, WorkspaceBrowser, WorkspaceBrowserEvent,
};
use dsh_client_web::units::u143c::{BrowserActivationReport, activate_static_settings_manifest};
use dsh_host::supervisor::{BackendController, ProcessBackend};
use dsh_prelude::anyhow;
use dsh_ui_prelude::components::{
    icon_button, list_scroll_area, scroll_area, switch_visual, truncated,
};
use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::gpui::{
    self, AnyElement, App, Application, ClipboardItem, Context, CursorStyle, Div, ElementId,
    Entity, ExternalPaths, FocusHandle, Focusable, FontWeight, KeyBinding, KeyDownEvent,
    KeyUpEvent, ListAlignment, ListState, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PathPromptOptions, ScrollHandle, SharedString, Styled, Subscription, Task, Timer,
    Window, actions, anchored, deferred, div, linear_color_stop, linear_gradient, point,
    prelude::*, px, relative,
};
use dsh_ui_prelude::layout::{self, SidebarPresentation};
use dsh_ui_prelude::locale::ns;
use dsh_ui_prelude::metrics::{composer as cm, conversation as conv, radius, sidebar as sb};
use dsh_ui_prelude::theme::appearance_from_window;
use dsh_ui_prelude::window::{
    leading_chrome_clearance, main_window_options, windows_caption_controls,
};
use dsh_ui_prelude::{
    ActiveTheme, Appearance, Catalog, DshAssets, Elevation, FishLogo, FocusRing, InputModality,
    Locale, Localize, Platform, Theme, WindowDragRegion, icon,
};
use dsh_util_workspace_path::units::u076c::{FileAddress, file_address_for, parse_file_address};
use futures::future::{FutureExt, LocalBoxFuture};
use futures::{SinkExt, StreamExt};
use model_picker::{ModelPicker, ModelPickerEvent};
use models_settings::NativeModelsSection;
use resilience::ResidencyLimits;
use serde_json::{Value, json};
use settings_integrations::{
    ClipboardWriteReceiver, ClipboardWriteSender, NativeAgentPresetsRemote, NativeClipboardWriter,
    NativeModelsHost, NativeRemoteConnectionRemote, NativeSettingsSchema,
    NativeSettingsUpdateRemote, remote_connection_call_raw, remote_connection_method_missing,
};
use terminal::TerminalPresentation;
use workspace_files::{
    BINARY_PREVIEW_BYTES, FileOperationKind, WorkspaceBackend, WorkspaceFileWatch,
    available_open_apps, open_target_path,
};

const MAX_RESIDENT_TURN_TAILS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeSessionView {
    Chat,
    Trajectory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeHeaderMenu {
    Views,
    Actions,
}

fn native_trajectory_locale(locale: Locale) -> TrajectoryLocale {
    match locale {
        Locale::Zh => TrajectoryLocale::Zh,
        Locale::En => TrajectoryLocale::En,
        Locale::Ja => TrajectoryLocale::Ja,
        Locale::Es => TrajectoryLocale::Es,
        Locale::Fr => TrajectoryLocale::Fr,
        Locale::De => TrajectoryLocale::De,
        Locale::Ru => TrajectoryLocale::Ru,
        Locale::Pt => TrajectoryLocale::Pt,
    }
}

fn trajectory_input_kind(event_type: &str) -> Option<InputNodeKind> {
    match event_type {
        "user/message" => Some(InputNodeKind::User),
        "user/steering" | "steering" => Some(InputNodeKind::Steering),
        "context/inject" | "context/injection" | "system/inject" => Some(InputNodeKind::Context),
        _ => None,
    }
}

fn trajectory_assistant_block(block: &Value) -> TrajectoryAssistantBlock {
    match block.get("type").and_then(Value::as_str) {
        Some("text") => TrajectoryAssistantBlock::Text {
            text: block
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        },
        Some("reasoning") => TrajectoryAssistantBlock::Reasoning {
            text: block
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        },
        Some("image") => TrajectoryAssistantBlock::Image {
            attachment: block.get("attachment").cloned().unwrap_or(Value::Null),
        },
        Some("tool-call" | "tool_call") => TrajectoryAssistantBlock::ToolCall {
            call_id: block
                .get("id")
                .or_else(|| block.get("callId"))
                .or_else(|| block.get("call_id"))
                .map(|value| match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                })
                .unwrap_or_default(),
            name: block
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            args_raw: block
                .get("arguments")
                .or_else(|| block.get("args"))
                .or_else(|| block.get("argsRaw"))
                .map(|value| match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                })
                .unwrap_or_default(),
        },
        _ => TrajectoryAssistantBlock::Other(block.clone()),
    }
}

fn trajectory_events_layout(events: &[CentralEvent]) -> TrajectoryLayoutInput {
    let mut nodes = Vec::new();
    let mut event_locations = HashMap::new();
    let mut running_calls = Vec::new();
    let mut partial: Option<PartialAssistant> = None;
    let mut partial_blocks: BTreeMap<(u32, u32, usize), TrajectoryAssistantBlock> = BTreeMap::new();
    let mut partial_key: Option<(u32, u32)> = None;
    for event in events {
        let seq = event.seq;
        let time = event.time as f64;
        let turn = event
            .data
            .get("turn")
            .and_then(Value::as_u64)
            .map(|turn| turn as u32);
        let step = event
            .data
            .get("step")
            .and_then(Value::as_u64)
            .map(|step| step as u32);
        if let (Some(turn), step) = (turn, step) {
            event_locations.insert(seq, TrajectoryConversationLocation { turn, step });
        }
        match event.type_name.as_str() {
            kind if trajectory_input_kind(kind).is_some() => {
                let content = event
                    .data
                    .get("content")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if !content.is_empty() {
                    nodes.push(TrajectoryConversationNode::Input(InputNode {
                        seq,
                        time,
                        kind: trajectory_input_kind(kind).expect("kind checked above"),
                        content,
                        source: event.data.get("source").cloned(),
                    }));
                }
            }
            "assistant/message" if event.is_append_surface() => {
                let blocks = event
                    .data
                    .get("message")
                    .and_then(|message| message.get("content"))
                    .and_then(Value::as_array)
                    .map(|blocks| blocks.iter().map(trajectory_assistant_block).collect())
                    .unwrap_or_default();
                if let (Some(turn), Some(step)) = (turn, step) {
                    nodes.push(TrajectoryConversationNode::Assistant(
                        AssistantMessageNode {
                            seq,
                            time,
                            turn,
                            step,
                            blocks,
                            usage: event.data.get("usage").cloned(),
                            timing: Some(AssistantTiming {
                                step_start_time: None,
                                first_token_time: event
                                    .data
                                    .get("firstTokenTime")
                                    .and_then(Value::as_f64),
                            }),
                            interrupted: event
                                .data
                                .get("interrupted")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                        },
                    ));
                }
            }
            "assistant/live-chunk" => {
                if let (Some(turn), Some(step), Some(chunk)) = (turn, step, event.data.get("chunk"))
                {
                    partial_key = Some((turn, step));
                    let index = chunk
                        .get("index")
                        .and_then(Value::as_u64)
                        .unwrap_or_default() as usize;
                    let key = (turn, step, index);
                    match chunk.get("type").and_then(Value::as_str) {
                        Some("text-delta") => {
                            let delta = chunk
                                .get("text")
                                .and_then(Value::as_str)
                                .unwrap_or_default();
                            match partial_blocks.entry(key).or_insert_with(|| {
                                TrajectoryAssistantBlock::Text {
                                    text: String::new(),
                                }
                            }) {
                                TrajectoryAssistantBlock::Text { text } => text.push_str(delta),
                                _ => {}
                            }
                        }
                        Some("reasoning-delta") => {
                            let delta = chunk
                                .get("text")
                                .and_then(Value::as_str)
                                .unwrap_or_default();
                            match partial_blocks.entry(key).or_insert_with(|| {
                                TrajectoryAssistantBlock::Reasoning {
                                    text: String::new(),
                                }
                            }) {
                                TrajectoryAssistantBlock::Reasoning { text } => {
                                    text.push_str(delta)
                                }
                                _ => {}
                            }
                        }
                        Some("tool-call-delta") => {
                            let call_id = chunk
                                .get("id")
                                .map(|value| match value {
                                    Value::String(text) => text.clone(),
                                    other => other.to_string(),
                                })
                                .unwrap_or_default();
                            let name = chunk
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned();
                            let delta = chunk
                                .get("argumentsDelta")
                                .and_then(Value::as_str)
                                .unwrap_or_default();
                            match partial_blocks.entry(key).or_insert_with(|| {
                                TrajectoryAssistantBlock::ToolCall {
                                    call_id,
                                    name,
                                    args_raw: String::new(),
                                }
                            }) {
                                TrajectoryAssistantBlock::ToolCall { args_raw, .. } => {
                                    args_raw.push_str(delta)
                                }
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                }
            }
            "tool/call" => {
                if let (Some(turn), Some(step)) = (turn, step) {
                    running_calls.push(RunningToolCall {
                        call_id: event
                            .data
                            .get("callId")
                            .or_else(|| event.data.get("id"))
                            .map(|value| match value {
                                Value::String(text) => text.clone(),
                                other => other.to_string(),
                            })
                            .unwrap_or_default(),
                        name: event
                            .data
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        args_raw: event
                            .data
                            .get("arguments")
                            .or_else(|| event.data.get("args"))
                            .map(|value| match value {
                                Value::String(text) => text.clone(),
                                other => other.to_string(),
                            })
                            .unwrap_or_default(),
                        time,
                        turn,
                        step,
                        phase: RunningToolCallPhase::Running,
                        sub_calls: Vec::new(),
                    });
                }
            }
            "tool/result" => {
                let call_id = event
                    .data
                    .get("callId")
                    .or_else(|| event.data.get("id"))
                    .map(|value| match value {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default();
                running_calls.retain(|call| call.call_id != call_id);
                let error = event.data.get("error").and_then(|error| {
                    Some(TrajectoryToolError {
                        name: error.get("name")?.as_str()?.to_owned(),
                        code: error.get("code")?.as_str()?.to_owned(),
                    })
                });
                nodes.push(TrajectoryConversationNode::ToolResult(ToolResultNode {
                    seq,
                    call_id,
                    call: event
                        .data
                        .get("name")
                        .and_then(Value::as_str)
                        .map(|name| ToolCallRef {
                            name: name.to_owned(),
                            args_raw: event
                                .data
                                .get("arguments")
                                .or_else(|| event.data.get("args"))
                                .map(|value| match value {
                                    Value::String(text) => text.clone(),
                                    other => other.to_string(),
                                })
                                .unwrap_or_default(),
                        }),
                    content: event
                        .data
                        .get("content")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                    call_time: event.data.get("callTime").and_then(Value::as_f64),
                    time,
                    is_error: event
                        .data
                        .get("isError")
                        .or_else(|| event.data.get("is_error"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    error,
                    sub_calls: Vec::new(),
                }));
            }
            "compaction/start" | "compaction/end" | "compaction/summary" => {
                nodes.push(TrajectoryConversationNode::Compaction { seq, time });
            }
            _ => {}
        }
    }
    if let Some((turn, step)) = partial_key {
        let blocks = partial_blocks
            .into_iter()
            .filter(|((block_turn, block_step, _), _)| *block_turn == turn && *block_step == step)
            .map(|(_, block)| block)
            .collect::<Vec<_>>();
        if !blocks.is_empty() {
            partial = Some(PartialAssistant {
                turn,
                step,
                blocks,
                timing: None,
            });
        }
    }
    TrajectoryLayoutInput {
        system_prompts: Vec::new(),
        nodes,
        event_locations,
        partial,
        running_calls,
        requests: Vec::new(),
        call_schemas: HashMap::new(),
    }
}

fn native_trajectory_turns(
    entries: &[CentralEvent],
    locale: Locale,
) -> Vec<dsh_client_ui_trajectory::units::u132a::TrajectoryTurnModel> {
    let input = trajectory_events_layout(entries);
    derive_trajectory_layout(
        &input,
        &TrajectoryTranslator::new(native_trajectory_locale(locale)),
    )
}

fn native_session_markdown(snapshot: &BrowserTranscriptSnapshot) -> String {
    let mut out = String::new();
    for row in &snapshot.rows {
        match row {
            BrowserTranscriptRow::Assistant(row) => {
                let text = row
                    .blocks
                    .iter()
                    .filter_map(|block| match block {
                        dsh_client_ui_chat::browser::BrowserAssistantBlock::Text { text } => {
                            Some(text.as_str())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if !text.trim().is_empty() {
                    out.push_str("## Assistant\n\n");
                    out.push_str(text.trim());
                    out.push_str("\n\n");
                }
            }
            BrowserTranscriptRow::Surface(row) if row.kind == "user" || row.kind == "steering" => {
                let text = content_text(&row.content);
                if !text.trim().is_empty() {
                    out.push_str("## User\n\n");
                    out.push_str(text.trim());
                    out.push_str("\n\n");
                }
            }
            BrowserTranscriptRow::Tool(row) => {
                out.push_str("## Tool: ");
                out.push_str(&row.call.name);
                out.push_str("\n\n```json\n");
                out.push_str(&row.call.args_raw);
                out.push_str("\n```\n\n");
            }
            _ => {}
        }
    }
    out
}

fn native_session_project_row(path: &str, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let home = std::env::var("HOME").ok();
    let shown =
        dsh_client_ui_session_panel::units::u126b::abbreviate_home_path(path, home.as_deref());
    let (directory, name) = dsh_client_ui_session_panel::units::u126b::path_parts_of(&shown);
    div()
        .id("session-panel-project")
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_h(px(36.0))
        .px(px(10.0))
        .rounded(px(radius::SM))
        .child(
            icon("folder-close")
                .size(16.0)
                .color(p.alias_label_secondary),
        )
        .child(
            div()
                .flex()
                .min_w_0()
                .flex_1()
                .items_baseline()
                .gap(px(4.0))
                .child(
                    div()
                        .text_color(p.alias_label_primary)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .child(name),
                )
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_color(p.alias_label_tertiary)
                        .text_size(px(12.0))
                        .child(directory),
                ),
        )
        .child(
            icon("ellipsis-outline")
                .size(16.0)
                .color(p.alias_label_tertiary),
        )
        .into_any_element()
}

fn native_header_menu_row(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: impl Into<SharedString>,
    action: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> gpui::Stateful<Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.0))
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .text_size(px(13.0))
        .text_color(p.alias_label_primary)
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .on_click(action)
        .child(icon(glyph).size(16.0).color(p.alias_label_secondary))
        .child(label.into())
}

actions!(
    dsh,
    [
        ToggleSidebar,
        ToggleFiles,
        NewSession,
        SendMessage,
        FocusNext,
        FocusPrevious,
        CloseDrawer,
        ToggleTerminal,
        NewTerminal,
        OpenSettings,
        Quit
    ]
);

/// Empty detection trims like the oracle input machine, but the admitted draft
/// remains the exact editor snapshot including edge whitespace.
fn composer_submission_body(draft: &str) -> Option<String> {
    (!draft.trim().is_empty()).then(|| draft.to_owned())
}

/// Read the busy-Enter preference the conversation settings expose under the
/// canonical `ui-conversation` namespace. Queue stays the default because it is
/// the only safe mode outside a steer-capable running Session.
fn busy_enter_preference(value: Option<&Value>) -> InputSubmitMode {
    match value.and_then(Value::as_str) {
        Some("steer") => InputSubmitMode::Steer,
        _ => InputSubmitMode::Queue,
    }
}

/// One-shot, external, and unknown subagents cannot accept steered input, so
/// they degrade every busy gesture to followup/queue admission.
fn composer_steering_available(subagent: Option<&api::SubagentAddress>) -> bool {
    match subagent {
        None => true,
        Some(address) => address.mode == api::SubagentMode::Continuable,
    }
}

fn composer_prompt_mode(mode: InputSubmitMode) -> PromptMode {
    match mode {
        InputSubmitMode::Queue => PromptMode::Queue,
        InputSubmitMode::Steer => PromptMode::Steer,
    }
}

/// Admission of one composer prompt past the Host round-trip. The completion
/// keeps running on the runtime after acceptance so dropping the race never
/// cancels the in-flight prompt.
enum ComposerAdmission {
    Accepted,
    Completed(api::RemoteResult<api::SessionPromptValue>),
    AcceptChannelClosed,
    TransportDropped,
}

/// Owns one installed main-session generation. Dropping the owner cancels the
/// foreground task before releasing the session reference, so a replaced poller
/// cannot outlive its reference or publish into a newer selection.
struct SessionRuntimeOwner {
    generation: u64,
    reference: Arc<SessionReference>,
    task: Option<gpui::Task<()>>,
}

impl SessionRuntimeOwner {
    fn new(generation: u64, reference: Arc<SessionReference>) -> Self {
        Self {
            generation,
            reference,
            task: None,
        }
    }
}

impl Drop for SessionRuntimeOwner {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            drop(task);
        }
        self.reference.release();
    }
}

/// A `recentViews` reference releases itself when the shell evicts or replaces it.
/// Keeping this as a wrapper makes every removal path release exactly once.
struct RetainedRecentSession(SessionReference);

impl Drop for RetainedRecentSession {
    fn drop(&mut self) {
        self.0.release();
    }
}

/// Composer projections retained in typed scalar form. Copying only these
/// fixed-size wire views keeps projection residency independent of the rest of
/// the Session projection store (inbox, catalogs, and other variable-size keys).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ComposerProjectionValues {
    session_stats: Option<SessionStatsWireProjection>,
    token_usage: Option<TokenUsageWireProjection>,
    context_pressure: Option<ContextPressureProjection>,
    context_breakdown: Option<ContextBreakdown>,
}

fn composer_projection_values(session: &api::Session) -> ComposerProjectionValues {
    let projections = &session.projections;
    ComposerProjectionValues {
        session_stats: projections
            .get(SESSION_STATS_KEY)
            .and_then(|value| decode_session_stats(&value)),
        token_usage: projections
            .get(TOKEN_USAGE_KEY)
            .and_then(|value| decode_token_usage(&value)),
        context_pressure: projections
            .get(CONTEXT_PRESSURE_KEY)
            .and_then(|value| decode_context_pressure(&value)),
        context_breakdown: projections
            .get(CONTEXT_BREAKDOWN_KEY)
            .and_then(|value| decode_context_breakdown(&value)),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WorkspaceSessionHint {
    session_id: api::SessionId,
    workspace_id: String,
    path: String,
}

/// Oracle `displayTitleOf`: durable title, project directory basename, then
/// raw id. The workspace-selection hint is a local cwd bridge only while the
/// Host list projection is still converging.
fn oracle_session_display_title(
    title: Option<&str>,
    cwd: Option<&str>,
    workspace_hint_path: Option<&str>,
    id: &str,
) -> String {
    if let Some(title) = title {
        return title.to_owned();
    }
    for path in [cwd, workspace_hint_path].into_iter().flatten() {
        if path.is_empty() {
            continue;
        }
        let base = dsh_util_workspace_path::workspace_title_of(path);
        if !base.is_empty() {
            return base;
        }
    }
    id.to_owned()
}

/// Composer placeholder posture. `Hero` is only the new/blank-session home
/// posture; any evidence that the active conversation already exists uses the
/// ordinary session prompt even if transcript replay is still catching up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ComposerPlaceholderMode {
    #[default]
    Hero,
    Session,
}

/// Oracle Conversation shell phase. `Hero` is the only state that may show
/// home copy; `Settling` keeps the existing-session composer mounted but
/// invisible while history replay makes blankness unknowable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConversationShellPhase {
    Hero,
    Settling,
    Active,
}

/// Port of `conversationPhase` plus the hero/settling decision in the
/// TypeScript `ConversationMainPanel`. Catalog blank evidence stands in for
/// the blank state the oracle's lazily materialized Session object already
/// carries before its open round-trip settles.
#[allow(clippy::too_many_arguments)]
fn conversation_shell_phase(
    session_present: bool,
    live_session_blank: Option<bool>,
    live_awaiting_first_turn: Option<bool>,
    live_prompt_attempted: Option<bool>,
    live_running: bool,
    live_open_state: Option<api::OpenState>,
    binding_pending: bool,
    selected_session_blank: Option<bool>,
    conversation_active: bool,
) -> ConversationShellPhase {
    if !session_present {
        return ConversationShellPhase::Hero;
    }
    let blank = live_session_blank.or(selected_session_blank);
    let nonblank_active = blank == Some(false) && live_awaiting_first_turn != Some(true);
    let active = conversation_active || live_running || nonblank_active;
    let shell_blank = !active && live_prompt_attempted != Some(true);
    if !shell_blank {
        return ConversationShellPhase::Active;
    }
    // A reference starts opening as soon as it is retained. Before the native
    // binding is installed there is no live open state, which is the same
    // replay-settling window rather than evidence of a blank home session.
    let loading = binding_pending || live_open_state == Some(api::OpenState::Loading);
    if loading && selected_session_blank != Some(true) {
        return ConversationShellPhase::Settling;
    }
    if live_open_state == Some(api::OpenState::Open) || selected_session_blank == Some(true) {
        ConversationShellPhase::Hero
    } else {
        ConversationShellPhase::Active
    }
}

fn composer_placeholder_mode(
    session_present: bool,
    live_session_blank: Option<bool>,
    live_open_state: Option<api::OpenState>,
    selected_session_blank: Option<bool>,
    transcript_has_rows: bool,
) -> ComposerPlaceholderMode {
    if transcript_has_rows
        || live_session_blank == Some(false)
        || selected_session_blank == Some(false)
    {
        return ComposerPlaceholderMode::Session;
    }
    if !session_present
        || selected_session_blank == Some(true)
        || (live_session_blank == Some(true) && live_open_state == Some(api::OpenState::Open))
    {
        ComposerPlaceholderMode::Hero
    } else {
        // An existing Session whose blankness is still unknown is settling,
        // not a hero. The oracle keeps hero copy out of that loading state.
        ComposerPlaceholderMode::Session
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeTurnEndReason {
    Aborted,
    Interrupted,
    Error,
    MaxTokens,
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CompletedTurnEvidence {
    turn: u64,
    seq: u64,
    start_seq: Option<u64>,
    process_seq: Option<u64>,
    start_time_ms: Option<i64>,
    end_time_ms: i64,
    reason: Option<NativeTurnEndReason>,
}

fn native_turn_end_reason(data: &Value) -> Option<NativeTurnEndReason> {
    match data
        .get("reason")
        .and_then(|reason| reason.get("kind"))
        .and_then(Value::as_str)
    {
        Some("aborted") => Some(NativeTurnEndReason::Aborted),
        Some("interrupted") => Some(NativeTurnEndReason::Interrupted),
        Some("error") => Some(NativeTurnEndReason::Error),
        Some("max-tokens" | "maxTokens") => Some(NativeTurnEndReason::MaxTokens),
        Some("completed") => Some(NativeTurnEndReason::Completed),
        _ => None,
    }
}

fn completed_turn_evidence(entries: &[api::SessionEventLikeEntry]) -> Vec<CompletedTurnEvidence> {
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct OpenTurn {
        start_seq: Option<u64>,
        process_seq: Option<u64>,
        start_time_ms: Option<i64>,
        end: Option<CompletedTurnEvidence>,
    }

    let mut order = Vec::new();
    let mut turns: BTreeMap<u64, OpenTurn> = BTreeMap::new();
    for entry in entries {
        let api::SessionEventLikeEntry::Event(event) = entry else {
            continue;
        };
        let Some(turn) = event.data.get("turn").and_then(Value::as_u64) else {
            continue;
        };
        let evidence = turns.entry(turn).or_insert_with(|| {
            order.push(turn);
            OpenTurn::default()
        });
        match event.event_type.as_str() {
            "turn/start" if evidence.start_time_ms.is_none() => {
                evidence.start_seq = Some(event.seq.max(0) as u64);
                evidence.start_time_ms = Some(event.time);
            }
            "assistant/message" | "assistant/attempt" | "tool/call" | "tool/result"
            | "llm/retry"
                if evidence.process_seq.is_none() =>
            {
                evidence.process_seq = Some(event.seq.max(0) as u64);
            }
            "turn/end" if evidence.end.is_none() => {
                evidence.end = Some(CompletedTurnEvidence {
                    turn,
                    seq: event.seq.max(0) as u64,
                    start_seq: evidence.start_seq,
                    process_seq: evidence.process_seq,
                    start_time_ms: evidence.start_time_ms,
                    end_time_ms: event.time,
                    reason: native_turn_end_reason(&event.data),
                });
            }
            _ => {}
        }
    }
    order
        .into_iter()
        .filter_map(|turn| turns.get(&turn).and_then(|evidence| evidence.end))
        .collect()
}

fn project_turn_tail_rows(entries: &[api::SessionEventLikeEntry]) -> Vec<Row> {
    let events: Vec<SessionEventLikeRef<'_>> = entries
        .iter()
        .filter_map(|entry| {
            let event = entry.as_event()?;
            Some(SessionEventLikeRef {
                event_type: &event.event_type,
                seq: event.seq.max(0) as u64,
                time: event.time.max(0) as u64,
                data: &event.data,
                surface_op: event
                    .surface_op
                    .as_ref()
                    .and_then(|op| serde_json::from_value::<SurfaceOp>(op.clone()).ok()),
            })
        })
        .collect();
    let mut rows = scale_turn_tail_rows_for_browser(transcript_tail_rows(&events));
    let limits = ResidencyLimits::default();
    for row in &mut rows {
        enforce_row_budget(row, limits.max_item_bytes);
    }
    retain_rows_tail_within(&mut rows, MAX_RESIDENT_TURN_TAILS, limits.max_bytes);
    rows
}

fn skill_error_from_metadata(metadata: Option<&str>) -> Option<SkillToolError> {
    let value = serde_json::from_str::<Value>(metadata?).ok()?;
    let error = value.get("error")?.as_object()?;
    Some(SkillToolError {
        name: error.get("name")?.as_str()?.to_owned(),
        code: error.get("code")?.as_str()?.to_owned(),
    })
}

/// Rebuild the exact keyed skill payload retained by the flat transcript row.
fn skill_call_from_tool_row(row: &Row) -> Option<SkillCall> {
    let Row::Tool {
        call_id,
        name,
        phase,
        args_raw,
        result_content,
        is_error,
        metadata,
        ..
    } = row
    else {
        return None;
    };
    if name != "skill" {
        return None;
    }
    let args_raw = (!args_raw.is_empty()).then(|| args_raw.clone());
    match phase.as_str() {
        "preparing" => Some(SkillCall::Preparing),
        "result" => {
            let content = result_content
                .iter()
                .map(|part| {
                    if part.get("type").and_then(Value::as_str) == Some("text") {
                        if let Some(text) = part.get("text").and_then(Value::as_str) {
                            return SkillResultBlock::Text(text.to_owned());
                        }
                    }
                    SkillResultBlock::StructuredJson(
                        serde_json::to_string_pretty(part).unwrap_or_else(|_| "null".into()),
                    )
                })
                .collect();
            Some(SkillCall::Settled {
                call_id: call_id.clone(),
                args_raw,
                is_error: *is_error,
                error: skill_error_from_metadata(metadata.as_deref()),
                content,
            })
        }
        _ => Some(SkillCall::Started {
            call_id: call_id.clone(),
            args_raw,
        }),
    }
}

fn completed_turn_rows(
    turns: &[CompletedTurnEvidence],
    facts: &[dsh_client_ui_chat::browser::BrowserTurnFacts],
    locale: Locale,
) -> Vec<Row> {
    turns
        .iter()
        .filter_map(|turn| {
            let stopped = matches!(
                turn.reason,
                Some(NativeTurnEndReason::Aborted | NativeTurnEndReason::Interrupted)
            );
            let elapsed = turn
                .start_time_ms
                .map(|start| (turn.end_time_ms - start).max(1000));
            let duration = match (elapsed, stopped, turn.reason) {
                (Some(ms), false, reason) if reason != Some(NativeTurnEndReason::Error) => {
                    format_run_duration(ms, locale)
                }
                _ => Vec::new(),
            };
            let label = if stopped {
                chat_t(locale, "message.stopped")
            } else if turn.reason == Some(NativeTurnEndReason::Error) {
                chat_t(locale, "message.turnProcess.failed")
            } else if duration.is_empty() {
                chat_t(locale, "message.turnProcess.worked")
            } else {
                chat_t(locale, "message.turnProcess.took")
            };
            let facts = facts.iter().find(|facts| facts.turn as u64 == turn.turn);
            Some(Row::TurnStatus {
                seq: turn.process_seq.or(turn.start_seq).unwrap_or(turn.seq),
                label,
                duration,
                message_count: facts.map(|facts| facts.message_count),
                tool_call_count: facts.map(|facts| facts.tool_call_count),
                subagent_count: facts.map(|facts| facts.subagent_count),
            })
        })
        .collect()
}

#[derive(Clone, Debug, serde::Deserialize)]
struct NativeCommandInputDescriptor {
    hint: String,
    #[serde(default)]
    attachments: bool,
}

#[derive(Clone, Debug, serde::Deserialize)]
struct NativeCommandDescriptor {
    #[serde(default, rename = "definitionId")]
    definition_id: Option<String>,
    name: String,
    description: String,
    input: Option<NativeCommandInputDescriptor>,
}

/// First-party command identity aliases exactly as `commands/builtin.ts` publishes them.
fn native_builtin_command_name(descriptor: &NativeCommandDescriptor) -> Option<&'static str> {
    match descriptor.definition_id.as_deref() {
        Some("@deepseek-ai/dsh-command-goal") => Some("goal"),
        Some("@deepseek-ai/dsh-plan-mode") => Some("plan"),
        Some("@deepseek-ai/dsh-command-feedback") => Some("feedback"),
        Some("@deepseek-ai/dsh-command-compact") => Some("compact"),
        Some("@deepseek-ai/dsh-permission-presets") => Some("permission"),
        Some("@deepseek-ai/dsh-session-log-export") => Some("export"),
        _ => None,
    }
}

fn native_builtin_token(name: &str, localized: bool) -> Option<&'static str> {
    match (name, localized) {
        ("goal", false) => Some("goal"),
        ("plan", false) => Some("plan"),
        ("feedback", false) => Some("feedback"),
        ("compact", false) => Some("compact"),
        ("permission", false) => Some("permission"),
        ("export", false) => Some("export"),
        ("goal", true) => Some("目标"),
        ("plan", true) => Some("计划"),
        ("feedback", true) => Some("反馈"),
        ("compact", true) => Some("压缩"),
        ("permission", true) => Some("权限"),
        ("export", true) => Some("导出"),
        _ => None,
    }
}

/// Port of `resolveCommand`: an exact scoped command name wins; English and
/// Simplified Chinese first-party aliases then resolve through definitionId.
fn resolve_native_command<'a>(
    token: &str,
    descriptors: &'a [NativeCommandDescriptor],
) -> Option<&'a NativeCommandDescriptor> {
    if let Some(exact) = descriptors
        .iter()
        .find(|descriptor| descriptor.name == token)
    {
        return Some(exact);
    }
    let builtin = [
        "goal",
        "plan",
        "feedback",
        "compact",
        "permission",
        "export",
    ]
    .into_iter()
    .find(|name| {
        native_builtin_token(name, false) == Some(token)
            || native_builtin_token(name, true) == Some(token)
    })?;
    descriptors
        .iter()
        .find(|descriptor| native_builtin_command_name(descriptor) == Some(builtin))
}

fn native_command_token_spellings(descriptor: &NativeCommandDescriptor) -> Vec<String> {
    let mut spellings = vec![descriptor.name.clone()];
    if let Some(name) = native_builtin_command_name(descriptor) {
        for localized in [false, true] {
            if let Some(token) = native_builtin_token(name, localized) {
                if !spellings.iter().any(|known| known == token) {
                    spellings.push(token.to_owned());
                }
            }
        }
    }
    spellings
}

/// Exact-bytes fallback for hosts whose raw upload route is unavailable.
#[derive(Clone)]
struct GpuiUploadRemoteFacade {
    client: remote::HostUnaryClient,
}

#[async_trait]
impl FileUploadRemoteFacade for GpuiUploadRemoteFacade {
    async fn upload(
        &self,
        session_id: UploadSessionId,
        request: EncodedFileUploadRequest,
        signal: Option<UploadCancellationToken>,
    ) -> UploadRemoteResult<FileUploadValue> {
        if signal
            .as_ref()
            .is_some_and(UploadCancellationToken::is_cancelled)
        {
            return Err(UploadRemoteError::cancelled());
        }
        let call = self.client.unary_args::<FileUploadValue>(
            "fileUploads/upload",
            json!({ "agentId": session_id.as_str(), "request": request }),
        );
        let result = if let Some(signal) = signal {
            tokio::select! {
                result = call => result,
                () = signal.cancelled() => return Err(UploadRemoteError::cancelled()),
            }
        } else {
            call.await
        };
        result.map_err(|failure| UploadRemoteError {
            code: failure.code,
            message: failure.message,
            details: dsh_client_file_upload::units::u167a::error::detail_object(failure.details),
        })
    }
}

fn upload_failure_text(failure: UploadStoreFailure) -> UploadFailure {
    let (code, message, reason) = match failure {
        UploadStoreFailure::Remote(error) => {
            let reason = error
                .details
                .get("reason")
                .and_then(Value::as_str)
                .map(str::to_owned);
            (error.code, error.message, reason)
        }
        UploadStoreFailure::Attachment { code, message } => (code, message, None),
        UploadStoreFailure::Internal(message) => ("gateway/internal".to_owned(), message, None),
    };
    UploadFailure {
        code,
        message,
        reason,
    }
}

/// File upload provider backed by the authenticated raw Host route.
struct GpuiFileUploadProvider {
    runtime: FileUploadRuntime,
}

impl GpuiFileUploadProvider {
    fn new(client: remote::HostUnaryClient) -> Self {
        let mut headers = reqwest::header::HeaderMap::new();
        if let Ok(cookie) = reqwest::header::HeaderValue::from_str(client.cookie()) {
            headers.insert(reqwest::header::COOKIE, cookie);
        }
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let base = reqwest::Url::parse(client.base_url())
            .unwrap_or_else(|_| reqwest::Url::parse("http://127.0.0.1/").expect("valid fallback"));
        Self {
            runtime: FileUploadRuntime::new(
                Arc::new(GpuiUploadRemoteFacade { client }),
                Arc::new(ReqwestUploadTransport::from_client(http, base)),
            ),
        }
    }
}

async fn settle_upload<T, F>(
    mut work: std::pin::Pin<Box<F>>,
    cancellation: UploadCancellation,
) -> Result<T, UploadFailure>
where
    F: std::future::Future<Output = dsh_client_file_upload::units::u167a::ClientUploadResult<T>>,
{
    loop {
        if cancellation.aborted() {
            return Err(UploadFailure {
                code: "gateway/cancelled".to_owned(),
                message: "The operation was aborted.".to_owned(),
                reason: None,
            });
        }
        tokio::select! {
            result = &mut work => {
                return match result {
                    Ok(Ok(value)) => Ok(value),
                    Ok(Err(failure)) => Err(upload_failure_text(UploadStoreFailure::Remote(failure))),
                    Err(error) => Err(UploadFailure {
                        code: "gateway/internal".to_owned(),
                        message: error.to_string(),
                        reason: None,
                    }),
                };
            }
            () = tokio::time::sleep(Duration::from_millis(25)) => {}
        }
    }
}

#[async_trait]
impl FileUploadProvider for GpuiFileUploadProvider {
    async fn upload(
        &self,
        session_id: &str,
        file: DraftFile,
        name: Option<String>,
        cancellation: UploadCancellation,
        progress: dsh_client_ui_conversation::units::u119a::UploadProgress,
    ) -> UploadOutcome {
        let callback: dsh_client_file_upload::units::u167a::ProgressCallback =
            Arc::new(move |update| progress(update.loaded, update.total));
        let work = Box::pin(self.runtime.upload(
            UploadSessionId::new(session_id),
            UploadData::Blob(bytes::Bytes::from(file.bytes)),
            name,
            None,
            Some(callback),
        ));
        settle_upload(work, cancellation).await.map(|value| {
            dsh_client_ui_conversation::units::u119a::UploadReceipt {
                receipt_id: value.receipt_id.as_str().to_owned(),
                file: Some(
                    dsh_client_ui_conversation::units::u119a::slots::FileAttachmentRef {
                        attachment_id: value.file.attachment_id.as_str().to_owned(),
                        name: Some(value.file.name),
                        bytes: value.file.bytes,
                    },
                ),
            }
        })
    }

    async fn upload_image(
        &self,
        session_id: &str,
        file: DraftFile,
        media_type: dsh_client_ui_conversation::units::u119a::slots::ImageMediaType,
        name: Option<String>,
        cancellation: UploadCancellation,
        progress: dsh_client_ui_conversation::units::u119a::UploadProgress,
    ) -> UploadOutcome {
        let upload_media = match media_type.as_str() {
            "image/png" => dsh_client_file_upload::units::u167a::ImageMediaType::Png,
            "image/jpeg" => dsh_client_file_upload::units::u167a::ImageMediaType::Jpeg,
            "image/webp" => dsh_client_file_upload::units::u167a::ImageMediaType::Webp,
            _ => dsh_client_file_upload::units::u167a::ImageMediaType::Gif,
        };
        let callback: dsh_client_file_upload::units::u167a::ProgressCallback =
            Arc::new(move |update| progress(update.loaded, update.total));
        let work = Box::pin(self.runtime.upload_image(
            UploadSessionId::new(session_id),
            bytes::Bytes::from(file.bytes),
            upload_media,
            name,
            None,
            Some(callback),
        ));
        settle_upload(work, cancellation).await.map(|value| {
            dsh_client_ui_conversation::units::u119a::UploadReceipt {
                receipt_id: value.receipt_id.as_str().to_owned(),
                file: None,
            }
        })
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeSkillEntry {
    name: String,
    description: String,
    model_invocable: bool,
}

#[derive(Clone, Debug, serde::Deserialize)]
struct NativeSkillCatalog {
    skills: Vec<NativeSkillEntry>,
}

/// One composer draft attachment retained by the native shell. `path` remains
/// available for exact retry, while the Host receipt is the only prompt authority.
#[derive(Clone, Debug)]
struct NativeComposerAttachment {
    id: String,
    path: std::path::PathBuf,
    name: String,
    bytes: u64,
    media_type: Option<String>,
    image: bool,
    receipt_id: Option<String>,
    inline: bool,
    uploading: bool,
    progress: Option<f32>,
    failure: Option<String>,
}

impl NativeComposerAttachment {
    fn ready(&self) -> bool {
        (self.inline || self.receipt_id.is_some()) && !self.uploading && self.failure.is_none()
    }

    fn upload_state(&self) -> Upload {
        if self.uploading {
            Upload::Loading(self.progress)
        } else if self.failure.is_some() {
            Upload::Failed { retryable: true }
        } else {
            Upload::Ready
        }
    }
}

struct UnusableUploadRemote;

#[async_trait]
impl FileUploadRemoteFacade for UnusableUploadRemote {
    async fn upload(
        &self,
        _: UploadSessionId,
        _: EncodedFileUploadRequest,
        _: Option<UploadCancellationToken>,
    ) -> UploadRemoteResult<UploadFileReceipt> {
        Err(UploadRemoteError::internal(
            "exact-byte upload fallback is not used by the native composer",
        ))
    }
}

fn composer_image_media_type(path: &std::path::Path) -> Option<UploadImageMediaType> {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => Some(UploadImageMediaType::Png),
        Some("jpg" | "jpeg") => Some(UploadImageMediaType::Jpeg),
        Some("webp") => Some(UploadImageMediaType::Webp),
        Some("gif") => Some(UploadImageMediaType::Gif),
        _ => None,
    }
}

/// Upload through the migrated file-upload client and its Reqwest transport,
/// authenticating the native client with the supervised Host's loopback cookie.
async fn upload_composer_path(
    backend: Arc<BackendController<ProcessBackend>>,
    session_id: String,
    path: std::path::PathBuf,
    name: String,
    image: Option<UploadImageMediaType>,
    progress: dsh_client_file_upload::units::u167a::client::ProgressCallback,
) -> Result<Value, String> {
    let (base_url, cookie) = host_ready_metadata(&backend)
        .await
        .map_err(|error| error.describe())?;
    let base_url = reqwest::Url::parse(&format!("{}/", base_url.trim_end_matches('/')))
        .map_err(|error| format!("invalid Host URL: {error}"))?;
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::COOKIE,
        reqwest::header::HeaderValue::from_str(&cookie)
            .map_err(|error| format!("invalid Host authentication cookie: {error}"))?,
    );
    let client = reqwest::Client::builder()
        .default_headers(headers)
        .build()
        .map_err(|error| format!("file upload client construction failed: {error}"))?;
    let runtime = FileUploadRuntime::new(
        Arc::new(UnusableUploadRemote),
        Arc::new(ReqwestUploadTransport::from_client(client, base_url)),
    );
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|error| format!("File read failed: {error}"))?;
    let session_id = UploadSessionId::new(session_id);
    let result = if let Some(media_type) = image {
        runtime
            .upload_image(
                session_id,
                bytes::Bytes::from(bytes),
                media_type,
                Some(name),
                None,
                Some(progress),
            )
            .await
            .map(|receipt| receipt.map(|value| serde_json::to_value(value).unwrap_or(Value::Null)))
    } else {
        runtime
            .upload(
                session_id,
                UploadData::Blob(bytes::Bytes::from(bytes)),
                Some(name),
                None,
                Some(progress),
            )
            .await
            .map(|receipt| receipt.map(|value| serde_json::to_value(value).unwrap_or(Value::Null)))
    };
    match result {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(error.message),
        Err(error) => Err(error.to_string()),
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
struct NativeFileReferenceCandidate {
    path: String,
    kind: ReferenceCandidateKind,
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeSessionReferenceCandidate {
    session_id: String,
    label: String,
    display_title: Option<String>,
    cwd: Option<String>,
    same_workspace: bool,
    created_at: i64,
    mention: String,
}

/// Live `@` completion generation owned by the shell. Rows are the exact
/// ui-reference projection; endpoint absence/ failure publishes an empty ready
/// generation rather than manufacturing browser-side workspace scans.
#[derive(Clone, Debug)]
struct NativeReferenceMenu {
    hit: dsh_client_ui_input_trigger::units::u141b::TriggerHit,
    generation: u64,
    loading: bool,
    drilled: bool,
    rows: Vec<ReferenceCandidateRow>,
}

/// Browser-localStorage equivalent backed by the shell's shared JSON file.
struct NavigationFileStorage {
    inner: Arc<terminal::FileKeyValueStorage>,
}

impl StoreKeyValueStorage for NavigationFileStorage {
    fn get(&self, key: &str) -> Result<Option<String>, dsh_client_store::units::u139b::StoreError> {
        Ok(TerminalKeyValueStorage::get(&*self.inner, key))
    }

    fn set(
        &self,
        key: &str,
        value: &str,
    ) -> Result<(), dsh_client_store::units::u139b::StoreError> {
        TerminalKeyValueStorage::set(&*self.inner, key, value)
            .map_err(dsh_client_store::units::u139b::StoreError::new)
    }

    fn remove(&self, key: &str) -> Result<(), dsh_client_store::units::u139b::StoreError> {
        TerminalKeyValueStorage::remove(&*self.inner, key)
            .map_err(dsh_client_store::units::u139b::StoreError::new)
    }
}

/// Durable main-view selection mirrored from the oracle's
/// `dsh.sessions.current` snapshot. Subagent identity is retained in the
/// schema even though ordinary Workspace rows select ordinary Sessions.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct MainSelection {
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<api::SessionId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subagent_address: Option<api::SubagentAddress>,
}

type MainSelectionStore = SnapshotStore<MainSelection>;

fn main_selection_store(storage: Arc<terminal::FileKeyValueStorage>) -> Arc<MainSelectionStore> {
    Arc::new(SnapshotStore::new(
        MainSelection::default(),
        FlushMode::Sync,
        Some(Persistence {
            name: "dsh.sessions.current".to_owned(),
            storage: Arc::new(NavigationFileStorage { inner: storage }),
        }),
    ))
}

#[derive(Default)]
struct ChatRuntime {
    assembler: BrowserTranscriptAssembler,
    /// Latest central-event window awaiting one observer-time engine replacement.
    /// Superseded windows are dropped unread instead of retaining every raw event.
    pending_central_events: Option<Vec<CentralEvent>>,
    composer_projections: ComposerProjectionValues,
    /// Scalar completed-turn evidence refolded with the transcript window.
    /// Payloads are dropped after assembly; each row keeps only ordering,
    /// timestamps, and terminal reason needed for exact elapsed copy.
    turn_statuses: Vec<CompletedTurnEvidence>,
    /// Completed-turn footer rows projected while the owned event window is
    /// in hand, then bounded and retained without duplicating the raw events.
    turn_tail_rows: Vec<Row>,
    session: Option<std::sync::Arc<api::Session>>,
    sessions: Option<std::sync::Arc<ClientSessions>>,
    session_client: Option<remote::HostUnaryClient>,
    host_runtime: Option<tokio::runtime::Handle>,
    workspaces: Option<Arc<ClientWorkspaceModel>>,
    workspace_follow: Option<remote::NativeWorkspaceFollowControl>,
    session_control: Option<remote::NativeSessionControl>,
    workspace_subscription: Option<workspace_api::WorkspaceSubscription>,
    active_session_id: Option<api::SessionId>,
    /// Catalog/creation evidence for whether the selected Session is blank.
    /// Live Session state takes precedence once installed; this bridges the
    /// selection before its binding finishes opening.
    active_session_blank: Option<bool>,
    /// The latest nonblank Session left by the main view. Retaining it before
    /// the old main reference drops closes the zero-reference reopen race;
    /// keeping only the latest left Session bounds native resident history.
    recent_session_view: Option<(api::SessionId, RetainedRecentSession)>,
    running_turn_start_ms: Option<i64>,
    running_turn_id: Option<u64>,
    session_runtime: Option<SessionRuntimeOwner>,
    session_generation: u64,
    active_workspace_hint: Option<WorkspaceSessionHint>,
    reference: Option<SessionReference>,
    terminals: Option<Arc<ClientTerminals>>,
    session_list_subscription: Option<Box<dyn Fn() + Send + Sync + 'static>>,
    error: Option<String>,
    backend_state: Option<launch::BackendState>,
    backend_revision: u64,
    revision: u64,
    main_selection: Option<Arc<MainSelectionStore>>,
}

fn runtime_event(entry: &api::SessionEventLikeEntry) -> BrowserEvent {
    match entry {
        api::SessionEventLikeEntry::Event(event) => BrowserEvent {
            kind: event.event_type.clone(),
            seq: event.seq.max(0) as f64,
            time: event.time as f64,
            data: event.data.clone(),
            surface_op: event.surface_op.clone(),
            transient: false,
        },
        api::SessionEventLikeEntry::Transient(event) => BrowserEvent {
            kind: event.event_type.clone(),
            seq: event.seq.max(0.0),
            time: event.time as f64,
            data: serde_json::json!({
                "attemptId": event.data.attempt_id,
                "turn": event.data.turn,
                "step": event.data.step,
                "chunk": event.data.chunk,
            }),
            surface_op: None,
            transient: true,
        },
    }
}

fn runtime_central_event(entry: &api::SessionEventLikeEntry) -> CentralEvent {
    let event = runtime_event(entry);
    CentralEvent {
        type_name: event.kind,
        seq: event.seq.max(0.0) as u64,
        time: event.time as i64,
        data: event.data,
        transient: matches!(entry, api::SessionEventLikeEntry::Transient(_)),
        surface_op: match entry {
            api::SessionEventLikeEntry::Event(event) => event
                .surface_op
                .as_ref()
                .and_then(Value::as_str)
                .map(str::to_owned),
            api::SessionEventLikeEntry::Transient(_) => None,
        },
    }
}

fn open_turns(entries: &[api::SessionEventLikeEntry]) -> Vec<(u64, i64)> {
    let mut open: Vec<(u64, i64)> = Vec::new();
    for entry in entries {
        let api::SessionEventLikeEntry::Event(event) = entry else {
            continue;
        };
        let Some(turn) = event.data.get("turn").and_then(Value::as_u64) else {
            continue;
        };
        match event.event_type.as_str() {
            "turn/start" => {
                if !open.iter().any(|(candidate, _)| *candidate == turn) {
                    open.push((turn, event.time));
                }
            }
            "turn/end" => open.retain(|(candidate, _)| *candidate != turn),
            _ => {}
        }
    }
    open
}

fn running_turn_start_ms(entries: &[api::SessionEventLikeEntry]) -> Option<i64> {
    open_turns(entries).last().map(|(_, time)| *time)
}

fn ended_turns(entries: &[api::SessionEventLikeEntry]) -> HashSet<u64> {
    entries
        .iter()
        .filter_map(|entry| {
            let api::SessionEventLikeEntry::Event(event) = entry else {
                return None;
            };
            if event.event_type != "turn/end" {
                return None;
            }
            event.data.get("turn").and_then(Value::as_u64)
        })
        .collect()
}

fn stop_trace(message: impl AsRef<str>) {
    if std::env::var_os("DSH_TRACE_STOP").is_some() {
        eprintln!("dsh-gpui stop: {}", message.as_ref());
    }
}

/// Validated Host `shortcuts.stopSequenceMs`, with the schema default while the
/// synced namespace is absent. This mirrors the browser service's volatile read.
fn stop_sequence_interval_ms(value: Option<&Value>) -> u64 {
    value
        .and_then(Value::as_u64)
        .filter(|value| (1..=2_147_483_646).contains(value))
        .unwrap_or(500)
}

impl ChatRuntime {
    fn owns_session_generation(&self, generation: u64) -> bool {
        self.session_runtime
            .as_ref()
            .is_some_and(|owner| owner.generation == generation)
    }

    fn snapshot(&self) -> BrowserTranscriptSnapshot {
        self.assembler.snapshot()
    }

    /// Replace the contiguous window while retaining no duplicate raw event
    /// vector. Browser rows own transcript state; central workflow events are
    /// held only until the shell consumes them once.
    fn replace_window(
        &mut self,
        entries: Arc<Vec<api::SessionEventLikeEntry>>,
        composer_projections: ComposerProjectionValues,
    ) {
        let ended_turns = ended_turns(&entries);
        let open_turns = open_turns(&entries);
        self.running_turn_start_ms = open_turns.last().map(|(_, time)| *time).or_else(|| {
            self.running_turn_start_ms.filter(|_| {
                self.running_turn_id
                    .is_some_and(|turn| !ended_turns.contains(&turn))
            })
        });
        // Bounded windows may begin after turn/start while the turn is still
        // streaming. Retain scalar active-turn identity across those
        // replacements, but clear it as soon as this window carries turn/end.
        self.running_turn_id = open_turns.last().map(|(turn, _)| *turn).or_else(|| {
            self.running_turn_id
                .filter(|turn| !ended_turns.contains(turn))
        });
        self.turn_statuses = completed_turn_evidence(&entries);
        self.turn_tail_rows = project_turn_tail_rows(&entries);
        let central_events = entries.iter().map(runtime_central_event).collect();
        self.assembler.replace(entries.iter().map(runtime_event));
        self.pending_central_events = Some(central_events);
        self.composer_projections = composer_projections;
        self.revision = self.revision.saturating_add(1);
    }

    fn take_central_events(&mut self) -> Option<Vec<CentralEvent>> {
        self.pending_central_events.take()
    }

    fn begin_text_submission(
        &mut self,
        text: String,
        content: Vec<api::PromptContentPart>,
        attachments: Vec<api::PendingSubmissionAttachment>,
        mode: PromptMode,
        attachment_parts: Vec<NativePromptAttachmentPart>,
        on_accept: Option<api::session::AcceptCallback>,
    ) -> Option<ComposerPromptSubmission> {
        let Some(session) = self.session.clone() else {
            self.error = Some("Host session is not connected".into());
            return None;
        };
        let submission = session.begin_submission(BeginSubmissionInput {
            mode,
            text: text.clone(),
            attachments,
            on_accept,
            on_retire: None,
        });
        Some(ComposerPromptSubmission {
            session,
            request_id: submission.request_id,
            generation: self.session_generation,
            mode,
            text,
            content,
            attachment_parts,
        })
    }
}

#[derive(Clone, Debug)]
enum NativePromptAttachmentPart {
    Receipt(String),
    InlineImage {
        path: std::path::PathBuf,
        media_type: String,
        name: Option<String>,
    },
}

/// Identity and content for one composer prompt whose local echo has been
/// registered but whose Host admission round-trip has not completed yet.
struct ComposerPromptSubmission {
    session: Arc<api::Session>,
    request_id: api::SessionRequestId,
    generation: u64,
    mode: PromptMode,
    text: String,
    content: Vec<api::PromptContentPart>,
    attachment_parts: Vec<NativePromptAttachmentPart>,
}

fn composer_draft_files_from_paths(paths: Vec<std::path::PathBuf>) -> Vec<DraftFile> {
    paths
        .into_iter()
        .filter(|path| path.is_file())
        .filter_map(|path| {
            let bytes = std::fs::read(&path).ok()?;
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".to_owned());
            let media_type = match path
                .extension()
                .and_then(|extension| extension.to_str())
                .map(|extension| extension.to_ascii_lowercase())
                .as_deref()
            {
                Some("png") => "image/png",
                Some("jpg" | "jpeg") => "image/jpeg",
                Some("webp") => "image/webp",
                Some("gif") => "image/gif",
                Some("txt" | "md" | "log" | "json" | "toml" | "yaml" | "yml") => "text/plain",
                Some("pdf") => "application/pdf",
                _ => "application/octet-stream",
            };
            Some(DraftFile::new(name, media_type, bytes))
        })
        .collect()
}

fn composer_image_limits(
    value: &Value,
) -> Option<dsh_client_ui_conversation::units::u119c::input_bar::ImageAttachmentLimits> {
    const IMAGE_MEDIA_TYPES: &[&str] = &["image/png", "image/jpeg", "image/webp", "image/gif"];
    Some(
        dsh_client_ui_conversation::units::u119c::input_bar::ImageAttachmentLimits {
            media_types: IMAGE_MEDIA_TYPES,
            max_images_per_message: value.get("maxImagesPerMessage")?.as_u64()? as usize,
            max_image_bytes: value.get("maxImageBytes")?.as_u64()?,
            max_message_image_bytes: value.get("maxMessageImageBytes")?.as_u64()?,
            max_image_dimension: value.get("maxImageDimension")?.as_u64()? as u32,
        },
    )
}

fn composer_prompt_parts(
    controller: &ConversationController,
    attachment_ids: &[String],
    uploads: &DraftFileUploads,
) -> Result<
    (
        Vec<api::PromptContentPart>,
        Vec<api::session::PendingSubmissionAttachment>,
    ),
    String,
> {
    let attachments = controller.resolve_draft_attachments(attachment_ids);
    if attachments.len() != attachment_ids.len() {
        return Err(
            "conversation.sendSession: one or more draft attachments are no longer available"
                .into(),
        );
    }
    let mut content = Vec::new();
    let mut echo_attachments = Vec::new();
    for attachment in &attachments {
        match attachment {
            ComposerAttachment::File(file) => {
                let Some(DraftFileUpload::Ready {
                    receipt_id,
                    file: uploaded,
                }) = uploads.get(&file.id)
                else {
                    return Err(
                        "conversation.sendSession: one or more files have not finished uploading"
                            .into(),
                    );
                };
                content.push(api::PromptContentPart::File {
                    receipt_id: api::FileUploadReceiptId(receipt_id.clone()),
                });
                if let Some(uploaded) = uploaded {
                    echo_attachments.push(api::session::PendingSubmissionAttachment::File(
                        api::FileAttachmentRef {
                            id: uploaded.attachment_id.clone(),
                            name: uploaded.name.clone(),
                            media_type: Some(file.file.media_type.clone()),
                            bytes: uploaded.bytes,
                        },
                    ));
                }
            }
            ComposerAttachment::Image(image) => {
                if let Some(receipt_id) = uploads
                    .get(&image.id)
                    .and_then(DraftFileUpload::ready_receipt)
                {
                    content.push(api::PromptContentPart::File {
                        receipt_id: api::FileUploadReceiptId(receipt_id.to_owned()),
                    });
                } else {
                    let encoded =
                        dsh_client_ui_conversation::units::u119a::encode_image(&image.file)?;
                    let dsh_client_ui_conversation::units::u119a::PromptContent::Image {
                        media_type,
                        data,
                        name,
                    } = encoded
                    else {
                        unreachable!("encode_image always returns image content")
                    };
                    content.push(api::PromptContentPart::Image {
                        media_type: media_type.as_str().to_owned(),
                        data,
                        name,
                    });
                }
                echo_attachments.push(api::session::PendingSubmissionAttachment::Image(
                    api::session::PendingSubmissionImage {
                        preview_url: image.preview_url.clone(),
                        name: (!image.file.name.is_empty()).then(|| image.file.name.clone()),
                        width: image.width,
                        height: image.height,
                    },
                ));
            }
        }
    }
    Ok((content, echo_attachments))
}

/// Admit one registered composer echo through the same Session object operation
/// as the browser oracle: local echo first, Host prompt round-trip second.
async fn submit_composer_prompt(
    submission: &ComposerPromptSubmission,
) -> api::RemoteResult<api::SessionPromptValue> {
    let mut content = submission.content.clone();
    for attachment in &submission.attachment_parts {
        match attachment {
            NativePromptAttachmentPart::Receipt(receipt_id) => {
                content.push(api::PromptContentPart::File {
                    receipt_id: api::FileUploadReceiptId::new(receipt_id.clone()),
                });
            }
            NativePromptAttachmentPart::InlineImage {
                path,
                media_type,
                name,
            } => {
                let bytes = tokio::fs::read(path).await.map_err(|error| {
                    api::RemoteFailure::internal(format!("File read failed: {error}"))
                })?;
                use base64::Engine as _;
                content.push(api::PromptContentPart::Image {
                    media_type: media_type.clone(),
                    data: base64::engine::general_purpose::STANDARD.encode(bytes),
                    name: name.clone(),
                });
            }
        }
    }
    if !submission.text.is_empty() {
        content.push(api::PromptContentPart::Text {
            text: submission.text.clone(),
        });
    }
    submission
        .session
        .prompt(
            content,
            submission.mode,
            None,
            Some(submission.request_id.clone()),
        )
        .await
}

fn retain_recent_session_view(
    sessions: &Arc<ClientSessions>,
    workspaces: Option<&Arc<ClientWorkspaceModel>>,
    session_id: &api::SessionId,
) -> Option<RetainedRecentSession> {
    let listed_nonblank = sessions
        .list_snapshot()
        .by_id
        .get(session_id)
        .is_some_and(|summary| !summary.blank);
    let archived = workspaces.is_some_and(|workspaces| {
        workspaces
            .snapshot()
            .archived_session_ids
            .iter()
            .any(|archived| archived == session_id.as_str())
    });
    if !listed_nonblank || archived {
        return None;
    }
    let target = sessions
        .subagent_address(session_id)
        .map(SessionTarget::Subagent)
        .unwrap_or_else(|| SessionTarget::Session(session_id.clone()));
    sessions
        .retain(target, "recentViews", vec![], None, None)
        .ok()
        .map(RetainedRecentSession)
}

fn install_session_runtime(
    runtime_entity: Entity<ChatRuntime>,
    sessions: std::sync::Arc<ClientSessions>,
    terminals: Arc<ClientTerminals>,
    session_id: api::SessionId,
    workspace_hint: Option<WorkspaceSessionHint>,
    cx: &mut App,
) {
    let Ok(reference) = sessions.retain(
        SessionTarget::Session(session_id.clone()),
        "mainView",
        vec!["conversation".into()],
        Some(true),
        None,
    ) else {
        let _ = runtime_entity.update(cx, |runtime, cx| {
            runtime.error = Some("Unable to retain session".into());
            cx.notify();
        });
        return;
    };
    let reference = Arc::new(reference);
    let entity = runtime_entity.clone();
    let generation = entity.update(cx, |runtime, cx| {
        let generation = runtime.session_generation.wrapping_add(1);
        runtime.session_generation = generation;
        let previous_session = runtime.active_session_id.clone();
        if previous_session.as_ref() != Some(&session_id) {
            // One bounded native recent view: evict the prior holder (or drop
            // the current target's helper reference because mainView owns it now).
            runtime.recent_session_view = None;
            runtime.recent_session_view = previous_session.and_then(|previous| {
                retain_recent_session_view(&sessions, runtime.workspaces.as_ref(), &previous)
                    .map(|reference| (previous, reference))
            });
        }
        if let Some(previous) = runtime.session_runtime.take() {
            drop(previous);
        }
        runtime.session_runtime =
            Some(SessionRuntimeOwner::new(generation, Arc::clone(&reference)));
        runtime.active_session_id = Some(session_id.clone());
        runtime.active_session_blank = if workspace_hint.is_some() {
            Some(true)
        } else {
            sessions
                .list_snapshot()
                .by_id
                .get(&session_id)
                .map(|summary| summary.blank)
        };
        runtime.session = None;
        runtime.sessions = Some(sessions.clone());
        runtime.terminals = Some(terminals.clone());
        let replace_hint = workspace_hint.is_some()
            || runtime
                .active_workspace_hint
                .as_ref()
                .map(|hint| &hint.session_id)
                != Some(&session_id);
        if replace_hint {
            runtime.active_workspace_hint = workspace_hint;
        }
        if let Some(selection) = &runtime.main_selection {
            selection.set(MainSelection {
                session_id: Some(session_id.clone()),
                subagent_address: sessions.subagent_address(&session_id),
            });
        }
        runtime.error = None;
        runtime.running_turn_id = None;
        runtime.running_turn_start_ms = None;
        runtime.replace_window(Arc::new(Vec::new()), ComposerProjectionValues::default());
        cx.notify();
        generation
    });

    let weak = entity.downgrade();
    let ready_reference = Arc::clone(&reference);
    let task = cx.spawn(async move |cx| match ready_reference.ready().await {
        Ok(binding) => {
            let source = binding.event_source.clone();
            let initial_window = source.snapshot();
            let initial_revision = initial_window.revision;
            let initial_entries = initial_window.entries;
            let initial_projections = composer_projection_values(&binding.session);
            let Some(entity) = weak.upgrade() else {
                return;
            };
            let published = entity
                .update(cx, |runtime, cx| {
                    if !runtime.owns_session_generation(generation) {
                        return false;
                    }
                    runtime.session = Some(binding.session.clone());
                    runtime.sessions = Some(sessions.clone());
                    runtime.terminals = Some(terminals.clone());
                    runtime.replace_window(initial_entries, initial_projections);
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !published {
                return;
            }
            drop(entity);

            let session = binding.session.clone();
            let watched_session_id = session_id.clone();
            cx.spawn(async move |cx| {
                // Coalesce synchronous event/projection publication into one
                // bounded notification. The latest window is reread once per
                // generation instead of cloning it on a fixed polling timer.
                let (notice_tx, mut notice_rx) = tokio::sync::mpsc::channel::<()>(1);
                let event_notice = notice_tx.clone();
                let unsubscribe_events = source.subscribe(Arc::new(move || {
                    let _ = event_notice.try_send(());
                }));
                let projection_notice = notice_tx.clone();
                let unsubscribe_projections =
                    session.projections.subscribe_any(Arc::new(move || {
                        let _ = projection_notice.try_send(());
                    }));
                let _ = notice_tx.try_send(());
                drop(notice_tx);
                let mut revision = initial_revision;
                let mut last_projections = Some(initial_projections);
                loop {
                    tokio::select! {
                        notice = notice_rx.recv() => {
                            if notice.is_none() {
                                break;
                            }
                        }
                        _ = gpui::Timer::after(std::time::Duration::from_secs(1)) => {}
                    }
                    while notice_rx.try_recv().is_ok() {}
                    let Some(entity) = weak.upgrade() else {
                        break;
                    };
                    let session_still_active = entity
                        .update(cx, |runtime, _| runtime.owns_session_generation(generation))
                        .unwrap_or(false);
                    if !session_still_active {
                        break;
                    }
                    let window = source.snapshot();
                    let projections = composer_projection_values(&session);
                    let events_changed = window.revision != revision;
                    let projections_changed = last_projections != Some(projections);
                    if !events_changed && !projections_changed {
                        continue;
                    }
                    revision = window.revision;
                    last_projections = Some(projections);
                    let entries = window.entries;
                    let keep_watching = entity
                        .update(cx, |runtime, cx| {
                            if !runtime.owns_session_generation(generation) {
                                return false;
                            }
                            runtime.replace_window(entries, projections);
                            cx.notify();
                            true
                        })
                        .unwrap_or(false);
                    if !keep_watching {
                        break;
                    }
                }
                unsubscribe_events();
                unsubscribe_projections();
            })
            .detach();
        }
        Err(error) => {
            let Some(entity) = weak.upgrade() else {
                return;
            };
            let _ = entity.update(cx, |runtime, cx| {
                if runtime.owns_session_generation(generation) {
                    runtime.error = Some(error);
                    cx.notify();
                }
            });
        }
    });
    let _ = entity.update(cx, |runtime, _cx| {
        if let Some(owner) = runtime.session_runtime.as_mut()
            && owner.generation == generation
        {
            owner.task = Some(task);
        }
    });
}

/// Oracle `PluginArtworkTerminal`, converted as SVG bytes rather than redrawn with native shapes.
const TERMINAL_ARTWORK_SVG: &str = r##"<svg width="36" height="36" viewBox="0 0 36 36" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M10 11L16.606 17.606C16.6841 17.6841 16.6841 17.8107 16.606 17.8888L10 24.4948" stroke="#679EFE" stroke-width="3.5"/><path d="M20.1211 24.4946H26.8685" stroke="#679EFE" stroke-width="3.5"/></svg>"##;

/// Oracle `CompassGlyph`, converted as SVG bytes rather than redrawn with native shapes.
const GUIDE_COMPASS_SVG: &str = r#"<svg width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 14C11.3137 14 14 11.3137 14 8C14 4.68629 11.3137 2 8 2C4.68629 2 2 4.68629 2 8C2 11.3137 4.68629 14 8 14Z" stroke="currentColor"/><path d="M10.6101 5.39014L8.99014 8.99014L5.39014 10.6101L7.01014 7.01014L10.6101 5.39014Z" fill="currentColor"/></svg>"#;

/// Oracle `GuideArtworkFiles`, converted as SVG bytes rather than redrawn with native shapes.
const GUIDE_FILES_ARTWORK_SVG: &str = r##"<svg width="36" height="36" viewBox="0 0 36 36" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M10.7603 27.922H24.6817C26.3441 27.922 27.1753 27.922 27.8102 27.5984C28.3687 27.3139 28.8228 26.8598 29.1074 26.3012C29.4309 25.6663 29.4309 24.8351 29.4309 23.1727V15.4936" stroke="#FFCD78" stroke-width="1.97886"/><path d="M13.1597 8.07812C13.4182 8.07818 13.6727 8.14336 13.8989 8.26855L16.7554 9.84961C16.9817 9.97485 17.2369 10.041 17.4956 10.041H26.106C26.9492 10.0412 27.6323 10.7251 27.6323 11.5684V24.5371C27.6323 25.3805 26.9483 26.0645 26.105 26.0645H8.09619C7.25281 26.0645 6.56884 25.3805 6.56885 24.5371V9.60449C6.56909 8.76133 7.25297 8.07812 8.09619 8.07812H13.1597ZM9.81592 14.5508V16.5293H24.3999V14.5508H9.81592Z" fill="#FFBC4D"/></svg>"##;

/// Oracle `GuideArtworkBrowser`, converted as SVG bytes rather than redrawn with native shapes.
const GUIDE_BROWSER_ARTWORK_SVG: &str = r##"<svg width="36" height="36" viewBox="0 0 36 36" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M17.9995 28.1465C23.6034 28.1465 28.1461 23.6038 28.1461 18C28.1461 12.3963 23.6034 7.85352 17.9995 7.85352C12.3958 7.85352 7.85303 12.3963 7.85303 18C7.85303 23.6038 12.3958 28.1465 17.9995 28.1465Z" stroke="#539CFA" stroke-width="2"/><path d="M8.57764 18H27.4211" stroke="#539CFA" stroke-width="2" stroke-linecap="square"/><path d="M17.999 28.1467C20.0576 28.1467 21.6228 23.6039 21.6228 18C21.6228 12.3963 20.0576 7.85352 17.999 7.85352" stroke="#539CFA" stroke-width="2"/><path d="M17.9992 28.1467C15.9407 28.1467 14.3755 23.6039 14.3755 18C14.3755 12.3963 15.9407 7.85352 17.9992 7.85352" stroke="#539CFA" stroke-width="2"/></svg>"##;
const GUIDE_MORE_ARTWORK_SVG: &str = r##"<svg width="22" height="22" viewBox="0 0 22 22" fill="none" xmlns="http://www.w3.org/2000/svg" stroke="#A6B2C7" stroke-width="1.38181"><path d="M5.45873 5.04102H7.90157C8.57615 5.04102 9.123 5.58787 9.123 6.26244V8.70528C9.123 9.37986 8.57615 9.92671 7.90157 9.92671H5.45873C4.78415 9.92671 4.2373 9.37986 4.2373 8.70528V6.26244C4.2373 5.58787 4.78415 5.04102 5.45873 5.04102Z"/><path d="M5.45873 12.9805H7.90157C8.57615 12.9805 9.123 13.5273 9.123 14.2019V16.6447C9.123 17.3193 8.57615 17.8662 7.90157 17.8662H5.45873C4.78415 17.8662 4.2373 17.3193 4.2373 16.6447V14.2019C4.2373 13.5273 4.78415 12.9805 5.45873 12.9805Z"/><path d="M13.3992 12.9805H15.842C16.5166 12.9805 17.0634 13.5273 17.0634 14.2019V16.6447C17.0634 17.3193 16.5166 17.8662 15.842 17.8662H13.3992C12.7246 17.8662 12.1777 17.3193 12.1777 16.6447V14.2019C12.1777 13.5273 12.7246 12.9805 13.3992 12.9805Z"/><path d="M15.0692 3.86523V6.91879M15.0692 6.91879V9.97235M15.0692 6.91879H12.0156M15.0692 6.91879H18.1227"/></svg>"##;

/// Shell choices are Host-provided wire data displayed in one transient menu.
/// The count and complete retained text stay bounded even if a malformed Host
/// returns an unreasonable discovery result.
const MAX_TERMINAL_SHELLS: usize = 64;
const MAX_TERMINAL_SHELL_TEXT_BYTES: usize = 64 * 1024;

fn terminal_shell_bytes(shell: &HostTerminalShell) -> usize {
    shell.path.len() + shell.name.len() + shell.args.iter().map(String::len).sum::<usize>()
}

fn bounded_terminal_shells(shells: Vec<HostTerminalShell>) -> Vec<HostTerminalShell> {
    let mut bytes = 0usize;
    shells
        .into_iter()
        .take(MAX_TERMINAL_SHELLS)
        .filter(|shell| {
            let next = bytes.saturating_add(terminal_shell_bytes(shell));
            let allowed = next <= MAX_TERMINAL_SHELL_TEXT_BYTES;
            if allowed {
                bytes = next;
            }
            allowed
        })
        .collect()
}

fn inline_svg(svg: &'static str, size: f32) -> gpui::Img {
    gpui::img(Arc::new(gpui::Image::from_bytes(
        gpui::ImageFormat::Svg,
        svg.as_bytes().to_vec(),
    )))
    .size(px(size))
    .flex_none()
}

fn rgba_svg_hex(color: gpui::Rgba) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        (color.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.b.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn inline_svg_current_color(svg: &str, size: f32, color: gpui::Rgba) -> gpui::Img {
    let recolored = svg.replace("currentColor", &rgba_svg_hex(color));
    gpui::img(Arc::new(gpui::Image::from_bytes(
        gpui::ImageFormat::Svg,
        recolored.into_bytes(),
    )))
    .size(px(size))
    .flex_none()
}

fn ui_session_list(
    list: &api::SessionListState,
    current_session: Option<&api::SessionId>,
) -> ui_workspace_model::SessionListState {
    let by_id = list
        .by_id
        .iter()
        .map(|(id, summary)| {
            let projection_values = summary
                .projection_values
                .as_ref()
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|(key, value)| {
                            value.as_str().map(|value| (key.clone(), value.to_owned()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let mut retained_by = summary.retained_by.clone();
            // The shell has one main selection even while controller retention
            // publication is converging through a selection handoff. Rebuild
            // that invariant deterministically: HashMap iteration must never
            // choose a stale main row and hide the current blank Session.
            retained_by.remove("mainView");
            if current_session == Some(id) {
                retained_by.insert("mainView".into(), 1);
            }
            (
                id.as_str().to_owned(),
                ui_workspace_model::SessionSummary {
                    id: id.as_str().to_owned(),
                    title: summary.title.clone(),
                    blank: summary.blank,
                    origin: summary
                        .origin
                        .map(|_| "subagent".to_owned())
                        .unwrap_or_default(),
                    running: summary.running,
                    updated_at: summary.updated_at.max(0) as u64,
                    cwd: summary.cwd.clone(),
                    retained_by,
                    projection_values,
                },
            )
        })
        .collect();
    let projections_by_session = list
        .projections_by_session
        .iter()
        .map(|(id, projection)| {
            let catalog = projection
                .values
                .get("subagentCatalog")
                .and_then(Value::as_array)
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| {
                            entry
                                .get("id")
                                .or_else(|| entry.get("sessionId"))
                                .and_then(Value::as_str)
                                .map(|id| ui_workspace_model::SubagentCatalogEntry {
                                    id: id.to_owned(),
                                })
                        })
                        .collect()
                })
                .unwrap_or_default();
            (
                id.as_str().to_owned(),
                ui_workspace_model::SessionProjectionValues {
                    subagent_catalog: catalog,
                },
            )
        })
        .collect();
    ui_workspace_model::SessionListState {
        ids: list.ids.iter().map(|id| id.as_str().to_owned()).collect(),
        by_id,
        projections_by_session,
        phase: match list.phase {
            api::SessionListPhase::Pending => ui_workspace_model::SnapshotPhase::Connecting,
            api::SessionListPhase::Ready => ui_workspace_model::SnapshotPhase::Ready,
        },
    }
}

fn ui_workspace_views(
    snapshot: &workspace_api::WorkspaceSnapshot,
) -> Vec<ui_workspace_model::WorkspaceView> {
    snapshot
        .items
        .iter()
        .map(|workspace| ui_workspace_model::WorkspaceView {
            workspace_id: workspace.workspace_id.clone(),
            path: workspace.path.clone(),
            title: workspace.title.clone(),
            created_at: workspace.created_at.clone(),
            session_ids: workspace.session_ids.clone(),
        })
        .collect()
}

fn project_browser_snapshot(
    session_list: &api::SessionListState,
    workspace_snapshot: Option<&workspace_api::WorkspaceSnapshot>,
    view_store: &WorkspaceViewStore,
    search_result_limit: usize,
    search_request: u64,
) -> BrowserSnapshot {
    let state = view_store.state();
    let (workspaces, archived_session_ids, pinned_session_ids, workspace_ready) =
        match workspace_snapshot {
            Some(snapshot) => (
                ui_workspace_views(snapshot),
                snapshot.archived_session_ids.clone(),
                snapshot.pinned_session_ids.clone(),
                matches!(snapshot.phase, workspace_api::WorkspaceListPhase::Ready)
                    && snapshot.state != workspace_api::WorkspaceLoadState::Loading,
            ),
            None => (Vec::new(), Vec::new(), Vec::new(), false),
        };
    let workspace_phase_ready = workspace_snapshot
        .is_some_and(|snapshot| matches!(snapshot.phase, workspace_api::WorkspaceListPhase::Ready));
    // The GPUI shell is the owner principal of its Host. Publish explicit access
    // snapshots rather than letting rows implicitly infer capability; viewer/principal
    // denial can therefore be projected through the same map without changing rows.
    let workspace_access = workspaces
        .iter()
        .map(|workspace| {
            (
                workspace.workspace_id.clone(),
                [
                    "session/create",
                    "workspace/insertBefore",
                    "workspace/rename",
                    "workspace/delete",
                ]
                .into_iter()
                .map(|endpoint| (endpoint.to_owned(), true))
                .collect(),
            )
        })
        .collect();
    let session_access = session_list
        .ids
        .iter()
        .map(|session_id| {
            (
                session_id.as_str().to_owned(),
                [
                    "workspace/pinSession",
                    "workspace/unpinSession",
                    "workspace/archiveSession",
                    "workspace/unarchiveSession",
                    "workspace/insertSessionBefore",
                    "session/rename",
                    "session/fork",
                ]
                .into_iter()
                .map(|endpoint| (endpoint.to_owned(), true))
                .collect(),
            )
        })
        .collect();
    BrowserSnapshot {
        wide: true,
        panel_active: false,
        list: ui_session_list(session_list, None),
        statuses: ui_workspace_model::SessionStatuses::new(),
        workspaces,
        workspace_ready,
        workspace_phase_ready,
        archived_session_ids,
        pinned_session_ids,
        group_by: state.group_by,
        order_by: state.order_by,
        archived_filter: state.archived_filter,
        group_expansion: state.group_expansion.clone(),
        session_order_by_account: state.session_order_by_account.clone(),
        directory_flow_available: true,
        search_result_limit,
        search_request,
        home: std::env::var("HOME")
            .ok()
            .filter(|home| !home.is_empty())
            .or_else(|| {
                std::env::var("USERPROFILE")
                    .ok()
                    .filter(|home| !home.is_empty())
            }),
        workspace_access,
        session_access,
        session_reading_ready: true,

        file_manager_available: true,
        finder_available: cfg!(target_os = "macos"),
        search_shortcut_keys: None,
        add_shortcut_keys: None,
    }
}

fn active_browser_session_orders(snapshot: &BrowserSnapshot) -> HashMap<String, Vec<String>> {
    let current_blank = snapshot
        .list
        .main_session_id()
        .and_then(|id| snapshot.list.by_id.get(id))
        .filter(|summary| summary.blank)
        .map(|summary| summary.id.clone());
    let row_state = dsh_client_ui_workspace::units::u163a::tree::SessionRowState {
        pinned_session_ids: snapshot.pinned_session_ids.clone(),
        archived_session_ids: snapshot.archived_session_ids.clone(),
        archived_filter: snapshot.archived_filter,
    };
    let inputs = OrderingInputs {
        list: &snapshot.list,
        order_by: snapshot.order_by,
        session_order_by_account: &snapshot.session_order_by_account,
        row_state,
        current_blank,
    };
    let workspaces: Vec<_> = snapshot
        .workspaces
        .iter()
        .map(|workspace| {
            let mut ordered = workspace.clone();
            ordered.session_ids = ordered_workspace_sessions(workspace, &inputs);
            ordered
        })
        .collect();
    let ungrouped_members = ungrouped_member_ids(&snapshot.list, &snapshot.workspaces);
    let ungrouped = ordered_ungrouped_sessions(&ungrouped_members, &inputs);
    let flat = ordered_flat_sessions(&inputs);
    active_session_orders(&workspaces, &ungrouped, &flat)
}

fn recent_workspace_id(
    workspaces: &[workspace_api::WorkspaceView],
    sessions: &api::SessionListState,
) -> Option<String> {
    let mut selected = None;
    let mut selected_time = i64::MIN;
    for workspace in workspaces {
        let mut latest = i64::MIN;
        for session_id in &workspace.session_ids {
            if let Some(summary) = sessions
                .by_id
                .get(&api::SessionId::new(session_id.as_str()))
            {
                latest = latest.max(summary.updated_at);
            }
        }
        if latest == i64::MIN {
            latest = chrono::DateTime::parse_from_rfc3339(&workspace.created_at)
                .map(|time| time.timestamp_millis())
                .unwrap_or(0);
        }
        if selected.is_none() || latest > selected_time {
            selected = Some(workspace.workspace_id.clone());
            selected_time = latest;
        }
    }
    selected
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum StartupSavedSelection {
    Session(api::SessionId),
    WorkspaceBlank {
        workspace_id: String,
        session_id: api::SessionId,
    },
}

/// Oracle `restoreSelection` treats a saved nonblank Session, and every saved
/// ungrouped blank, as directly selectable. A saved Workspace member blank is
/// reusable only while membership, exact cwd, and archive state still agree;
/// otherwise startup falls through to the ordinary recent-Workspace blank flow.
fn startup_saved_selection(
    saved: &MainSelection,
    workspaces: &workspace_api::WorkspaceSnapshot,
    sessions: &api::SessionListState,
) -> Option<StartupSavedSelection> {
    let session_id = saved.session_id.as_ref()?;
    let summary = sessions.by_id.get(session_id)?;
    let workspace = workspaces.items.iter().find(|workspace| {
        workspace
            .session_ids
            .iter()
            .any(|member| member == session_id.as_str())
    });
    if !summary.blank || workspace.is_none() {
        return Some(StartupSavedSelection::Session(session_id.clone()));
    }
    let workspace = workspace.expect("checked above");
    if summary.cwd.as_deref() == Some(workspace.path.as_str())
        && !workspaces
            .archived_session_ids
            .iter()
            .any(|archived| archived == session_id.as_str())
    {
        return Some(StartupSavedSelection::WorkspaceBlank {
            workspace_id: workspace.workspace_id.clone(),
            session_id: session_id.clone(),
        });
    }
    None
}

fn hint_for_workspace_session(
    workspaces: &workspace_api::WorkspaceSnapshot,
    sessions: &api::SessionListState,
    session_id: &api::SessionId,
) -> Option<WorkspaceSessionHint> {
    workspace_location_for_session(workspaces, sessions, session_id).map(|(workspace_id, path)| {
        WorkspaceSessionHint {
            session_id: session_id.clone(),
            workspace_id,
            path,
        }
    })
}

/// Reopen a saved Workspace blank under the preset its projections recorded,
/// falling back to the Host default only when that preset no longer resolves.
/// This is the oracle's `restoreBlank`; ordinary New Session flows use
/// `connect_workspace_session` instead.
async fn restore_workspace_blank_session(
    sessions: Arc<ClientSessions>,
    workspaces: Arc<ClientWorkspaceModel>,
    workspace_id: String,
    session_id: api::SessionId,
) -> Result<WorkspaceSessionHint, String> {
    let workspace = workspaces
        .snapshot()
        .items
        .iter()
        .find(|workspace| workspace.workspace_id == workspace_id)
        .cloned()
        .ok_or_else(|| format!("unknown workspace {workspace_id}"))?;
    sessions.refresh_projections(session_id.clone()).await;
    let recorded = sessions
        .list_snapshot()
        .by_id
        .get(&session_id)
        .and_then(|summary| summary.projection_values.as_ref())
        .and_then(|values| values.get("agentPreset"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let request = |agent_preset: Option<String>| api::SessionCreateRequest {
        workspace_id: Some(api::WorkspaceId::new(workspace.workspace_id.clone())),
        cwd: None,
        session_id: Some(session_id.clone()),
        agent_preset,
    };
    let created = match recorded {
        Some(preset) => match sessions.create(request(Some(preset))).await {
            Ok(session_id) => Ok(session_id),
            Err(error)
                if matches!(
                    error.rpc_error.code.as_str(),
                    "agent-preset/not-found" | "agent-preset/invalid"
                ) =>
            {
                sessions.create(request(None)).await
            }
            Err(error) => Err(error),
        },
        None => sessions.create(request(None)).await,
    }
    .map_err(|error| error.to_string())?;
    Ok(WorkspaceSessionHint {
        session_id: created,
        workspace_id: workspace.workspace_id,
        path: workspace.path,
    })
}

async fn connect_workspace_session(
    sessions: Arc<ClientSessions>,
    workspaces: Arc<ClientWorkspaceModel>,
    workspace_id: String,
    agent_preset: Option<String>,
) -> Result<WorkspaceSessionHint, String> {
    let workspace_snapshot = workspaces.snapshot();
    let workspace = workspace_snapshot
        .items
        .iter()
        .find(|workspace| workspace.workspace_id == workspace_id)
        .cloned()
        .ok_or_else(|| format!("unknown workspace {workspace_id}"))?;
    let session_list = sessions.list_snapshot();
    let blank = session_list.ids.iter().find(|id| {
        let Some(summary) = session_list.by_id.get(*id) else {
            return false;
        };
        let listed = summary
            .projection_values
            .as_ref()
            .and_then(|values| values.get("agentPreset"))
            .and_then(Value::as_str);
        let preset_compatible = agent_preset
            .as_deref()
            .is_none_or(|wanted| listed.is_none_or(|listed| listed == wanted));
        summary.blank
            && preset_compatible
            && summary.cwd.as_deref() == Some(workspace.path.as_str())
            && workspace
                .session_ids
                .iter()
                .any(|member| member == id.as_str())
            && !workspace_snapshot
                .archived_session_ids
                .iter()
                .any(|archived| archived == id.as_str())
    });
    let session_id = sessions
        .create(api::SessionCreateRequest {
            workspace_id: Some(api::WorkspaceId::new(workspace.workspace_id.clone())),
            cwd: None,
            session_id: blank.cloned(),
            agent_preset,
        })
        .await
        .map_err(|error| error.to_string())?;
    Ok(WorkspaceSessionHint {
        session_id,
        workspace_id: workspace.workspace_id,
        path: workspace.path,
    })
}

fn workspace_location_for_session(
    workspace_snapshot: &workspace_api::WorkspaceSnapshot,
    sessions: &api::SessionListState,
    session_id: &api::SessionId,
) -> Option<(String, String)> {
    if let Some(workspace) = workspace_snapshot.items.iter().find(|workspace| {
        workspace
            .session_ids
            .iter()
            .any(|id| id == session_id.as_str())
    }) {
        return Some((workspace.workspace_id.clone(), workspace.path.clone()));
    }
    let cwd = select_session_directory(sessions, session_id)?;
    workspace_snapshot
        .items
        .iter()
        .find(|workspace| workspace.path == cwd)
        .map(|workspace| (workspace.workspace_id.clone(), workspace.path.clone()))
}

fn workspace_picker_selection(
    pending: Option<&str>,
    located: Option<String>,
    active_hint: Option<&str>,
) -> Option<String> {
    pending
        .map(str::to_owned)
        .or(located)
        .or_else(|| active_hint.map(str::to_owned))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum FileWorkspaceTarget {
    Manual,
    Rooted { key: String, path: String },
    Unresolved,
}

/// Resolve the file root owned by the active Session. The projected Session
/// working directory (then catalog cwd) is the access boundary, exactly as the
/// Host workspace-files scope resolves it. A matching Workspace path supplies
/// the stable workspace key; registered membership and creation hints bridge
/// catalog rows whose cwd projection has not arrived yet. A missing catalog
/// row is unresolved rather than a wrong root; only sessionless or explicitly
/// cwd-less state uses the launch root.
fn file_workspace_target_for_session(
    workspace_snapshot: Option<&workspace_api::WorkspaceSnapshot>,
    sessions: &api::SessionListState,
    active_session_id: Option<&api::SessionId>,
) -> FileWorkspaceTarget {
    let Some(session_id) = active_session_id else {
        return FileWorkspaceTarget::Manual;
    };
    if let Some(cwd) = select_session_directory(sessions, session_id) {
        if let Some(workspace) = workspace_snapshot.and_then(|snapshot| {
            snapshot
                .items
                .iter()
                .find(|workspace| workspace.path == cwd)
        }) {
            return FileWorkspaceTarget::Rooted {
                key: format!("workspace:{}", workspace.workspace_id),
                path: workspace.path.clone(),
            };
        }
        return FileWorkspaceTarget::Rooted {
            key: format!("cwd:{cwd}"),
            path: cwd,
        };
    }
    if let Some(workspace) = workspace_snapshot.and_then(|snapshot| {
        snapshot.items.iter().find(|workspace| {
            workspace
                .session_ids
                .iter()
                .any(|id| id == session_id.as_str())
        })
    }) {
        return FileWorkspaceTarget::Rooted {
            key: format!("workspace:{}", workspace.workspace_id),
            path: workspace.path.clone(),
        };
    }
    if sessions.by_id.contains_key(session_id) {
        FileWorkspaceTarget::Manual
    } else {
        FileWorkspaceTarget::Unresolved
    }
}

fn file_workspace_target_with_hint(
    workspace_hint: Option<&WorkspaceSessionHint>,
    workspace_snapshot: Option<&workspace_api::WorkspaceSnapshot>,
    sessions: &api::SessionListState,
    active_session_id: Option<&api::SessionId>,
) -> FileWorkspaceTarget {
    let target = file_workspace_target_for_session(workspace_snapshot, sessions, active_session_id);
    if matches!(target, FileWorkspaceTarget::Rooted { .. }) {
        return target;
    }
    if let Some(hint) = workspace_hint {
        if Some(&hint.session_id) == active_session_id {
            return FileWorkspaceTarget::Rooted {
                key: format!("workspace:{}", hint.workspace_id),
                path: hint.path.clone(),
            };
        }
    }
    target
}

#[derive(Clone)]
pub(crate) struct HostBridge {
    pub(crate) backend: Option<Arc<BackendController<ProcessBackend>>>,
    pub(crate) backend_error: Option<String>,
    pub(crate) runtime: tokio::runtime::Handle,
}

#[derive(Clone, Debug)]
pub(crate) struct HostRpcError {
    pub code: String,
    pub message: String,
    pub details: Value,
}

impl HostRpcError {
    fn transport(message: impl Into<String>) -> Self {
        Self {
            code: "transport/unavailable".into(),
            message: message.into(),
            details: json!({}),
        }
    }

    fn describe(&self) -> String {
        format!("{}: {}", self.code, self.message)
    }
}

#[derive(Debug)]
struct HostEvent {
    method: &'static str,
    result: Result<Value, String>,
}

#[derive(Debug)]
struct SettingsDescribeFailure {
    message: String,
    transport: bool,
}

/// Authorized account-notification Remote facade. It reuses the authenticated
/// Host bridge and keeps server-authored rosters inside the same small account
/// detail budget before they enter the lifecycle or render store.
struct NativeNotificationRemote {
    bridge: HostBridge,
    locale: Arc<std::sync::Mutex<String>>,
}

fn notification_client_metadata(locale: &str) -> Value {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "locale": locale,
        "timezoneOffsetSeconds": chrono::Local::now().offset().local_minus_utc(),
    })
}

#[async_trait::async_trait]
impl NotificationRemote for NativeNotificationRemote {
    async fn read(&self, locale: &str) -> anyhow::Result<Option<AccountNotificationBatch>> {
        if let Ok(mut active) = self.locale.lock() {
            *active = locale.to_owned();
        }
        let Some(backend) = self.bridge.backend.clone() else {
            anyhow::bail!("desktop backend is unavailable");
        };
        let value = host_rpc_named(
            &backend,
            "account/getNotifications",
            json!({ "client": notification_client_metadata(locale) }),
        )
        .await
        .map_err(|error| anyhow::anyhow!(error))?;
        if value.is_null() {
            return Ok(None);
        }
        if !HarnessShell::account_detail_allowed(&value) {
            anyhow::bail!("notification batch exceeded budget");
        }
        Ok(Some(serde_json::from_value(value)?))
    }

    async fn read_content(
        &self,
        id: &AccountNotificationId,
        locale: &str,
    ) -> anyhow::Result<Option<account_notifications::AccountNotification>> {
        let Some(backend) = self.bridge.backend.clone() else {
            anyhow::bail!("desktop backend is unavailable");
        };
        let value = host_rpc_named(
            &backend,
            "account/getNotificationContent",
            json!({
                "id": id.as_str(),
                "client": notification_client_metadata(locale),
            }),
        )
        .await
        .map_err(|error| anyhow::anyhow!(error))?;
        if value.is_null() {
            return Ok(None);
        }
        if !HarnessShell::account_detail_allowed(&value) {
            anyhow::bail!("notification content exceeded budget");
        }
        Ok(Some(serde_json::from_value(value)?))
    }

    async fn report_event(
        &self,
        id: &AccountNotificationId,
        event: AccountNotificationEvent,
    ) -> anyhow::Result<bool> {
        let Some(backend) = self.bridge.backend.clone() else {
            anyhow::bail!("desktop backend is unavailable");
        };
        host_rpc_named(
            &backend,
            "account/reportNotificationEvent",
            json!({
                "id": id.as_str(),
                "event": event,
                "client": notification_client_metadata(
                    &self.locale.lock().map(|locale| locale.clone()).unwrap_or_default(),
                ),
            }),
        )
        .await
        .map_err(|error| anyhow::anyhow!(error))?
        .as_bool()
        .ok_or_else(|| anyhow::anyhow!("invalid notification report response"))
    }
}

const COMPACTION_OPEN_EVENT: &str = "compaction/open";
const COMPACTION_SETTLED_EVENT: &str = "compaction/settled";
const MAX_COMPACTION_PREVIEW_BYTES: usize = 256 * 1024;
const MAX_COMPACTION_PREVIEW_TABS: usize = 16;

fn clip_text_bytes(text: &mut String, max_bytes: usize) {
    if text.len() <= max_bytes {
        return;
    }
    let mut end = max_bytes.saturating_sub(1);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push('…');
}

/// Session-history backend used by the canonical compaction preview opener.
/// It retains no event payload beyond the current RPC future; the opened
/// Markdown is owned by the sidebar tab and dropped when that tab closes.
struct NativeCompactionBackend {
    client: remote::HostUnaryClient,
    sessions: Arc<ClientSessions>,
    events: mpsc::Sender<HostEvent>,
}

#[async_trait]
impl CompactionPreviewBackend for NativeCompactionBackend {
    fn subagent_address(&self, session_id: &str) -> Option<SubagentSessionAddress> {
        let address = self
            .sessions
            .subagent_address(&api::SessionId::from(session_id))?;
        let mode = serde_json::to_value(address.mode)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "unknown".into());
        Some(SubagentSessionAddress {
            parent_session_id: address.parent_session_id.to_string(),
            child_session_id: address.child_session_id.to_string(),
            mode,
        })
    }

    async fn events_through(
        &self,
        address: &CompactionSessionAddress,
        summary_seq: u64,
    ) -> Result<Vec<CompactionEventRecord>, CompactionEventsFailure> {
        let address = match address {
            CompactionSessionAddress::Session { session_id } => api::SessionAddress::Session {
                session_id: api::SessionId::from(session_id.as_str()),
            },
            CompactionSessionAddress::Subagent(child) => api::SessionAddress::Subagent {
                parent_session_id: api::SessionId::from(child.parent_session_id.as_str()),
                child_session_id: api::SessionId::from(child.child_session_id.as_str()),
                mode: match child.mode.as_str() {
                    "one-shot" => api::SubagentMode::OneShot,
                    "continuable" => api::SubagentMode::Continuable,
                    "external" => api::SubagentMode::External,
                    _ => api::SubagentMode::Unknown,
                },
            },
        };
        let request = api::SessionPageRequest {
            address,
            through_seq: Some(summary_seq as i64),
            before_seq: None,
            max_messages: Some(1),
            turn_window: None,
        };
        let page = self
            .client
            .session_events_page(&request)
            .await
            .map_err(|error| CompactionEventsFailure(error.message))?;
        Ok(page
            .records
            .into_iter()
            .map(|record| CompactionEventRecord {
                seq: record.event.seq.max(0) as u64,
                event_type: record.event.event_type,
                data: record.event.data,
            })
            .collect())
    }

    fn open_summary_markdown(&self, key: String, mut markdown: String) {
        clip_text_bytes(&mut markdown, MAX_COMPACTION_PREVIEW_BYTES);
        let _ = self.events.send(HostEvent {
            method: COMPACTION_OPEN_EVENT,
            result: Ok(json!({"key": key, "markdown": markdown})),
        });
    }
}

fn sidebar_right_body(
    pane: &dsh_client_ui_sidebar_right::units::u161a::SidebarPaneState,
    _cx: &mut Context<SidebarRightView>,
) -> SharedString {
    let Some(active) = pane.active.as_deref() else {
        return SharedString::from("");
    };
    pane.tabs
        .iter()
        .find(|tab| {
            tab.id == "compaction-summary"
                && dsh_client_ui_sidebar_right::units::u161a::occurrence_key(tab) == active
        })
        .and_then(|tab| tab.resource.clone())
        .unwrap_or_default()
        .into()
}

impl HostBridge {
    fn spawn_rpc(&self, method: &'static str, args: Vec<Value>, events: mpsc::Sender<HostEvent>) {
        let Some(backend) = self.backend.clone() else {
            let _ = events.send(HostEvent {
                method,
                result: Err("desktop backend is unavailable".into()),
            });
            return;
        };
        self.runtime.spawn(async move {
            let result = host_rpc(&backend, method, args).await;
            let _ = events.send(HostEvent { method, result });
        });
    }

    fn spawn_rpc_named(&self, method: &'static str, args: Value, events: mpsc::Sender<HostEvent>) {
        let Some(backend) = self.backend.clone() else {
            let _ = events.send(HostEvent {
                method,
                result: Err("desktop backend is unavailable".into()),
            });
            return;
        };
        self.runtime.spawn(async move {
            let result = host_rpc_named(&backend, method, args).await;
            let _ = events.send(HostEvent { method, result });
        });
    }
    /// Positional generated-Remote call bridged from the Host Tokio runtime
    /// into a local future. GPUI feature controllers may await it without a
    /// Tokio reactor in their own executor context.
    pub(crate) fn rpc_local(
        &self,
        method: &'static str,
        args: Vec<Value>,
    ) -> LocalBoxFuture<'static, Result<Value, HostRpcError>> {
        let Some(backend) = self.backend.clone() else {
            return async move { Err(HostRpcError::transport("desktop backend is unavailable")) }
                .boxed_local();
        };
        let task = self
            .runtime
            .spawn(async move { host_rpc_typed(&backend, method, args).await });
        async move {
            task.await
                .map_err(|error| HostRpcError::transport(format!("Host task failed: {error}")))?
        }
        .boxed_local()
    }

    /// Generated-Remote call whose arguments already have their exact wire
    /// field names. Typert payloads are objects, not positional arrays.
    pub(crate) fn rpc_local_object(
        &self,
        method: &'static str,
        args: Value,
    ) -> LocalBoxFuture<'static, Result<Value, HostRpcError>> {
        let Some(backend) = self.backend.clone() else {
            return async move { Err(HostRpcError::transport("desktop backend is unavailable")) }
                .boxed_local();
        };
        let task = self
            .runtime
            .spawn(async move { host_rpc_named_typed(&backend, method, args).await });
        async move {
            task.await
                .map_err(|error| HostRpcError::transport(format!("Host task failed: {error}")))?
        }
        .boxed_local()
    }

    /// Subscribe to the Host `$events` stream and republish each emit frame on
    /// the shell's local event channel. The stream reconnects with bounded
    /// backoff so restart/sync notices survive Host reloads.
    pub(crate) fn spawn_events_stream(&self, events: mpsc::Sender<HostEvent>) {
        let Some(backend) = self.backend.clone() else {
            return;
        };
        self.runtime.spawn(async move {
            let mut failures = 0_u32;
            loop {
                let connected: Result<(), String> = async {
                    let Some((_, process_backend)) = backend.host() else {
                        return Err("desktop backend is not ready".to_owned());
                    };
                    let process = process_backend
                        .process()
                        .ok_or_else(|| "desktop host process is not ready".to_owned())?;
                    let mut ready_receiver = process.ready_receiver();
                    let ready = ready_receiver
                        .wait_for(Option::is_some)
                        .await
                        .map_err(|_| "desktop host readiness channel closed".to_owned())?
                        .clone()
                        .expect("ready receiver settled")
                        .map_err(|error| error.to_string())?;
                    let request = remote::mux_request(&ready.url, &ready.authentication_cookie)
                        .map_err(|error| error.to_string())?;
                    let (socket, _) = tokio_tungstenite::connect_async(request)
                        .await
                        .map_err(|error| error.to_string())?;
                    let (mut writer, mut reader) = socket.split();
                    let open = json!({
                        "type": "open",
                        "streamId": uuid::Uuid::new_v4().to_string(),
                        "endpoint": "$events",
                        "payload": { "args": {} },
                    });
                    writer
                        .send(tokio_tungstenite::tungstenite::Message::Text(
                            open.to_string().into(),
                        ))
                        .await
                        .map_err(|error| error.to_string())?;
                    // A replacement generation cannot replay notifications missed while
                    // the socket was down. Ask lifecycle subscribers to reconcile their
                    // baseline once the new logical stream is open.
                    let _ = events.send(HostEvent {
                        method: "$events",
                        result: Ok(json!({
                            "event": "plugin-manager/changed",
                            "args": [{ "reason": "connection-replaced" }],
                        })),
                    });
                    while let Some(message) = reader.next().await {
                        let Ok(tokio_tungstenite::tungstenite::Message::Text(text)) = message
                        else {
                            continue;
                        };
                        let Ok(frame) = serde_json::from_str::<Value>(&text) else {
                            continue;
                        };
                        if frame.get("type").and_then(Value::as_str) != Some("item") {
                            continue;
                        }
                        let value = frame.get("value").cloned().unwrap_or(Value::Null);
                        if value.get("type").and_then(Value::as_str) != Some("emit") {
                            continue;
                        }
                        if events
                            .send(HostEvent {
                                method: "$events",
                                result: Ok(json!({
                                    "event": value.get("event").cloned().unwrap_or(Value::Null),
                                    "args": value.get("args").cloned().unwrap_or(Value::Null),
                                })),
                            })
                            .is_err()
                        {
                            return Err("shell event receiver closed".to_owned());
                        }
                    }
                    Err("Host events stream closed".to_owned())
                }
                .await;
                if connected
                    .as_ref()
                    .err()
                    .is_some_and(|error| error == "shell event receiver closed")
                {
                    break;
                }
                failures = failures.saturating_add(1).min(6);
                tokio::time::sleep(Duration::from_millis(250 * u64::from(failures))).await;
            }
        });
    }

    /// Probe the served Host index for its published boot release and report
    /// it as a `shell/hostBootProbe` event: the decoded release JSON, null
    /// when the Host publishes none, or an Err when the probe never read the
    /// index (which is no evidence about the Host release at all).
    fn spawn_boot_probe(&self, events: mpsc::Sender<HostEvent>) {
        const METHOD: &'static str = "shell/hostBootProbe";
        let Some(backend) = self.backend.clone() else {
            return;
        };
        self.runtime.spawn(async move {
            let result = host_boot_release(&backend)
                .await
                .map(|release| match release {
                    Some(release) => json!({
                        "version": release.version,
                        "commit": release.commit,
                    }),
                    None => Value::Null,
                });
            let _ = events.send(HostEvent {
                method: METHOD,
                result,
            });
        });
    }
}

fn permission_catalog_text(
    preset: &Value,
    key: &str,
    budget: usize,
    total_text: &mut usize,
) -> Result<String, String> {
    const TOTAL_TEXT_BUDGET: usize = 64 * 1024;

    let text = preset
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("permission preset missing {key}"))?;
    if text.len() > budget {
        return Err("permission catalog exceeded the shell text memory budget".into());
    }
    *total_text = total_text.saturating_add(text.len());
    if *total_text > TOTAL_TEXT_BUDGET {
        return Err("permission catalog exceeded the shell catalog memory budget".into());
    }
    Ok(text.to_owned())
}

fn parse_permission_catalog(value: Value) -> Result<permission_domain::Catalog, String> {
    const OPTION_BUDGET: usize = 64;
    const TEXT_BUDGET: usize = 4 * 1024;
    const DESCRIPTION_BUDGET: usize = 8 * 1024;
    const TOTAL_TEXT_BUDGET: usize = 64 * 1024;

    let mut total_text = 0usize;
    let mut presets = |key: &str| -> Result<Vec<PermissionPreset>, String> {
        let rows = value
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("permission catalog missing {key}"))?;
        if rows.len() > OPTION_BUDGET {
            return Err(format!(
                "permission catalog exceeded the {OPTION_BUDGET}-option shell memory budget"
            ));
        }
        rows.iter()
            .map(|preset| {
                let description = preset.get("description").and_then(Value::as_str);
                if let Some(description) = description {
                    if description.len() > DESCRIPTION_BUDGET {
                        return Err(
                            "permission catalog exceeded the shell description memory budget"
                                .into(),
                        );
                    }
                    total_text = total_text.saturating_add(description.len());
                    if total_text > TOTAL_TEXT_BUDGET {
                        return Err(
                            "permission catalog exceeded the shell catalog memory budget".into(),
                        );
                    }
                }
                Ok(PermissionPreset {
                    value: permission_catalog_text(preset, "value", TEXT_BUDGET, &mut total_text)?,
                    name: permission_catalog_text(preset, "name", TEXT_BUDGET, &mut total_text)?,
                    description: description.map(str::to_owned),
                })
            })
            .collect()
    };
    let catalog = permission_domain::Catalog {
        session_options: presets("options")?,
        default_options: presets("defaultOptions")?,
        default_preset: {
            let default = value
                .get("defaultPreset")
                .and_then(Value::as_str)
                .ok_or_else(|| "permission catalog missing defaultPreset".to_owned())?;
            if default.len() > TEXT_BUDGET {
                return Err("permission catalog exceeded the shell text memory budget".into());
            }
            default.to_owned()
        },
    };
    Ok(catalog)
}

/// Generated `settings/mutate` arguments. Optional revisions are absent from
/// the object, matching the oracle's `undefined` wire semantics exactly.
pub(crate) fn settings_mutate_args(ns: &str, ops: Value, expected_revision: Option<u64>) -> Value {
    let mut args = json!({ "ns": ns, "ops": ops });
    if let Some(revision) = expected_revision {
        args["expectedRevision"] = json!(revision);
    }
    args
}

fn permission_mutation_args(mutation: &PermissionMutation) -> Value {
    settings_mutate_args(
        "permission",
        json!([{ "op": "set", "path": ["defaultPreset"], "value": mutation.preset.clone() }]),
        mutation.settings_revision,
    )
}

async fn permission_event_generation(
    bridge: &HostBridge,
    events: &mpsc::Sender<HostEvent>,
    invalidation_pending: &Arc<AtomicBool>,
    settings_invalidation_pending: &Arc<AtomicBool>,
) -> Result<(), HostRpcError> {
    use tokio_tungstenite::tungstenite::Message;

    let backend = bridge
        .backend
        .clone()
        .ok_or_else(|| HostRpcError::transport("desktop backend is unavailable"))?;
    let (base_url, cookie) = host_ready_metadata(&backend).await?;
    let request = remote::mux_request(&base_url, &cookie).map_err(|error| {
        HostRpcError::transport(format!("Remote event request failed: {error}"))
    })?;
    let socket_config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
        .read_buffer_size(16 * 1024)
        .write_buffer_size(8 * 1024)
        .max_write_buffer_size(64 * 1024)
        .max_message_size(Some(64 * 1024))
        .max_frame_size(Some(16 * 1024));
    let (socket, _) =
        tokio_tungstenite::connect_async_with_config(request, Some(socket_config), false)
            .await
            .map_err(|error| {
                HostRpcError::transport(format!("Remote event socket failed: {error}"))
            })?;
    let (mut writer, mut reader) = socket.split();
    let stream_id = uuid::Uuid::new_v4().to_string();
    let open = json!({
        "type": "open",
        "streamId": stream_id.clone(),
        "endpoint": "$events",
        "payload": { "args": {} },
    });
    writer
        .send(Message::Text(open.to_string().into()))
        .await
        .map_err(|error| HostRpcError::transport(format!("Remote event open failed: {error}")))?;
    let mut ready = false;
    while let Some(message) = reader.next().await {
        let message = message.map_err(|error| {
            HostRpcError::transport(format!("Remote event read failed: {error}"))
        })?;
        let Message::Text(text) = message else {
            if matches!(message, Message::Close(_)) {
                break;
            }
            continue;
        };
        let frame: Value = serde_json::from_str(&text).map_err(|error| {
            HostRpcError::transport(format!("Remote event frame was invalid JSON: {error}"))
        })?;
        if frame.get("streamId").and_then(Value::as_str) != Some(stream_id.as_str()) {
            continue;
        }
        match frame.get("type").and_then(Value::as_str) {
            Some("item") => {
                let value = frame.get("value").cloned().unwrap_or(Value::Null);
                if !ready {
                    if value.get("type").and_then(Value::as_str) != Some("ready") {
                        return Err(HostRpcError::transport(
                            "Remote event stream did not begin with ready",
                        ));
                    }
                    ready = true;
                    let _ = events.send(HostEvent {
                        method: "permissionPresets/events-ready",
                        result: Ok(Value::Null),
                    });
                    continue;
                }
                if value.get("type").and_then(Value::as_str) == Some("emit") {
                    let (method, pending) = match value.get("event").and_then(Value::as_str) {
                        Some("permission-presets/catalog-changed") => {
                            ("permission-presets/catalog-changed", invalidation_pending)
                        }
                        Some("settings/document-updated") => {
                            ("settings/document-updated", settings_invalidation_pending)
                        }
                        _ => continue,
                    };
                    if !pending.swap(true, Ordering::SeqCst)
                        && events
                            .send(HostEvent {
                                method,
                                result: Ok(Value::Null),
                            })
                            .is_err()
                    {
                        pending.store(false, Ordering::SeqCst);
                        return Err(HostRpcError::transport(
                            "Remote event listener receiver is closed",
                        ));
                    }
                }
            }
            Some("error") => {
                let message = frame
                    .get("error")
                    .and_then(|error| error.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("Remote event stream failed");
                return Err(HostRpcError::transport(message.to_owned()));
            }
            Some("end") => {
                return Err(HostRpcError::transport(
                    "Remote event stream ended unexpectedly",
                ));
            }
            _ => {}
        }
    }
    Err(HostRpcError::transport(
        "Remote event stream carrier disconnected",
    ))
}

fn start_permission_event_listener(
    bridge: HostBridge,
    events: mpsc::Sender<HostEvent>,
    invalidation_pending: Arc<AtomicBool>,
    settings_invalidation_pending: Arc<AtomicBool>,
) {
    let runtime = bridge.runtime.clone();
    runtime.spawn(async move {
        loop {
            let _ = permission_event_generation(
                &bridge,
                &events,
                &invalidation_pending,
                &settings_invalidation_pending,
            )
            .await;
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    });
}

async fn host_origin(
    backend: &Arc<BackendController<ProcessBackend>>,
) -> Result<String, HostRpcError> {
    let (_, process_backend) = backend
        .host()
        .ok_or_else(|| HostRpcError::transport("desktop backend is not ready"))?;
    let process = process_backend
        .process()
        .ok_or_else(|| HostRpcError::transport("desktop host process is not ready"))?;
    let mut ready_receiver = process.ready_receiver();
    let ready = ready_receiver
        .wait_for(Option::is_some)
        .await
        .map_err(|_| HostRpcError::transport("desktop host readiness channel closed"))?
        .clone()
        .expect("ready receiver settled")
        .map_err(|error| HostRpcError::transport(error.to_string()))?;
    let url = reqwest::Url::parse(&ready.url)
        .map_err(|error| HostRpcError::transport(format!("invalid Host URL: {error}")))?;
    Ok(url.origin().ascii_serialization())
}

/// Byte ceiling for one probed index page; the boot row sits in the head of
/// a small document, so anything past the budget is truncated before parsing
/// rather than retained whole.
const BOOT_PROBE_BUDGET: usize = 1024 * 1024;

/// Fetch the Host index page and decode the boot release its injections
/// publish. Errors mean the index could not be read at all; `Ok(None)` means
/// the read Host publishes no release identity.
async fn host_boot_release(
    backend: &Arc<BackendController<ProcessBackend>>,
) -> Result<Option<WebBootRelease>, String> {
    let (_, process_backend) = backend
        .host()
        .ok_or_else(|| "desktop backend is not ready".to_owned())?;
    let process = process_backend
        .process()
        .ok_or_else(|| "desktop host process is not ready".to_owned())?;
    let mut ready_receiver = process.ready_receiver();
    let ready = ready_receiver
        .wait_for(Option::is_some)
        .await
        .map_err(|_| "desktop host readiness channel closed".to_owned())?
        .clone()
        .expect("ready receiver settled")
        .map_err(|error| error.to_string())?;
    let url = format!("{}/", ready.url.trim_end_matches('/'));
    let response = reqwest::Client::new()
        .get(url)
        .header(reqwest::header::COOKIE, ready.authentication_cookie)
        .send()
        .await
        .map_err(|error| format!("host boot probe transport failure: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "host boot probe transport failure: HTTP {}",
            response.status()
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("host boot probe read failure: {error}"))?;
    let bounded = &bytes[..bytes.len().min(BOOT_PROBE_BUDGET)];
    let html = String::from_utf8_lossy(bounded);
    Ok(host_release_from_index_html(&html))
}

async fn host_rpc(
    backend: &Arc<BackendController<ProcessBackend>>,
    method: &str,
    args: Vec<Value>,
) -> Result<Value, String> {
    host_rpc_typed(backend, method, args)
        .await
        .map_err(|error| error.describe())
}

/// Invoke a generated Remote endpoint with its required plain-object argument map.
/// Positional arrays are retained only for legacy non-settings compatibility callers.
async fn host_rpc_named(
    backend: &Arc<BackendController<ProcessBackend>>,
    method: &str,
    args: Value,
) -> Result<Value, String> {
    host_rpc_named_typed(backend, method, args)
        .await
        .map_err(|error| error.message)
}

async fn host_ready_metadata(
    backend: &Arc<BackendController<ProcessBackend>>,
) -> Result<(String, String), HostRpcError> {
    // Startup races the supervised Host child: the shell issues its first
    // reads before the backend reaches Ready, and an instant failure here was
    // the red Disconnected indicator that only a manual reconnect cleared.
    // Await the attempt for a bounded window instead of failing the first
    // call of every cold launch.
    let mut attempts = 0_u32;
    let (_, process_backend) = loop {
        if let Some(host) = backend.host() {
            break host;
        }
        attempts += 1;
        if attempts > 300 {
            return Err(HostRpcError::transport("desktop backend is not ready"));
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
    let process = process_backend
        .process()
        .ok_or_else(|| HostRpcError::transport("desktop host process is not ready"))?;
    let mut ready_receiver = process.ready_receiver();
    let ready = ready_receiver
        .wait_for(Option::is_some)
        .await
        .map_err(|_| HostRpcError::transport("desktop host readiness channel closed"))?
        .clone()
        .expect("ready receiver settled")
        .map_err(|error| HostRpcError::transport(error.to_string()))?;
    Ok((ready.url, ready.authentication_cookie))
}

/// Project the shell's legacy positional calls onto the exact named Typert
/// argument object. The gateway rejects arrays outright; an unknown non-empty
/// positional call therefore fails before transport instead of becoming a
/// malformed request.
fn positional_rpc_args(method: &str, args: Vec<Value>) -> Result<Value, HostRpcError> {
    fn named(
        method: &str,
        args: Vec<Value>,
        names: &'static [&'static str],
    ) -> Result<Value, HostRpcError> {
        if args.len() > names.len() {
            return Err(HostRpcError::transport(format!(
                "invalid positional call for {method}: expected at most {} argument(s), got {}",
                names.len(),
                args.len()
            )));
        }
        let object = names
            .iter()
            .copied()
            .zip(args)
            .map(|(name, value)| (name.to_owned(), value))
            .collect::<serde_json::Map<_, _>>();
        Ok(Value::Object(object))
    }

    match method {
        "settings/describe"
        | "settings/openSettingsDocument"
        | "llm/listProviders"
        | "llm/listConfigurableProviders"
        | "session/modelCatalog"
        | "agentPresets/list"
        | "pluginManager/listBundles"
        | "permissionPresets/catalog" => {
            if args.is_empty() {
                Ok(json!({}))
            } else {
                Err(HostRpcError::transport(format!(
                    "invalid positional call for {method}: expected 0 argument(s), got {}",
                    args.len()
                )))
            }
        }
        "settings/mutate" => named(method, args, &["ns", "ops", "expectedRevision"]),
        "settings/update" => named(method, args, &["ns", "patch", "expectedRevision"]),
        "settings/replace" => named(method, args, &["ns", "section", "expectedRevision"]),
        "credentials/describe" => named(method, args, &["refs"]),
        "credentials/set" => named(method, args, &["ref", "value"]),
        "credentials/unset" => named(method, args, &["ref"]),
        "llm/discoverModels" => named(method, args, &["settingsNs", "request"]),
        "productAnalytics/report" => named(method, args, &["event"]),
        "permissionPresets/set" => named(method, args, &["request"]),
        _ if args.is_empty() => Ok(json!({})),
        _ => Err(HostRpcError::transport(format!(
            "invalid positional call for {method}: no wire-name projection is registered"
        ))),
    }
}

pub(crate) async fn host_rpc_typed(
    backend: &Arc<BackendController<ProcessBackend>>,
    method: &str,
    args: Vec<Value>,
) -> Result<Value, HostRpcError> {
    let args = positional_rpc_args(method, args)?;
    host_rpc_args_typed(backend, method, args).await
}

/// Generated Typert unary call with its exact named-argument object.
pub(crate) async fn host_rpc_named_typed(
    backend: &Arc<BackendController<ProcessBackend>>,
    method: &str,
    args: Value,
) -> Result<Value, HostRpcError> {
    host_rpc_args_typed(backend, method, args).await
}

async fn host_rpc_args_typed(
    backend: &Arc<BackendController<ProcessBackend>>,
    method: &str,
    args: Value,
) -> Result<Value, HostRpcError> {
    let (base_url, authentication_cookie) = host_ready_metadata(backend).await?;
    let url = format!(
        "{}/api/{method}",
        base_url.trim_end_matches('/'),
        method = method
    );
    let body = json!({
        "type": "client-request",
        "rpcId": uuid::Uuid::new_v4().to_string(),
        "method": method,
        "payload": { "args": args },
    });
    let response = reqwest::Client::new()
        .post(url)
        .header(reqwest::header::COOKIE, authentication_cookie)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|error| {
            HostRpcError::transport(format!("transport failure for {method}: {error}"))
        })?;
    if !response.status().is_success() {
        // Receiving any HTTP response proves the Host connection exists. Endpoint
        // absence or gateway failure is a bounded surface error, not a dropped
        // backend connection.
        return Err(HostRpcError {
            code: "gateway/http".into(),
            message: format!(
                "Host endpoint {method} failed with HTTP {}",
                response.status()
            ),
            details: json!({ "status": response.status().as_u16() }),
        });
    }
    let envelope: Value = response.json().await.map_err(|error| {
        HostRpcError::transport(format!("invalid response for {method}: {error}"))
    })?;
    let result = envelope.get("result").ok_or_else(|| {
        HostRpcError::transport(format!("invalid response for {method}: missing result"))
    })?;
    if result.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(result.get("value").cloned().unwrap_or(Value::Null))
    } else {
        let error = result.get("error").cloned().unwrap_or_else(|| json!({}));
        Err(HostRpcError {
            code: error
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or("gateway/internal")
                .to_owned(),
            message: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("remote call failed")
                .to_owned(),
            details: error.get("details").cloned().unwrap_or_else(|| json!({})),
        })
    }
}

#[derive(Default)]
struct DesktopCarrierSlots {
    channel: Option<DesktopChannelState>,
    update: Option<DesktopUpdatePresentation>,
}

type DesktopUpdateListener = Box<dyn Fn(DesktopUpdatePresentation) + 'static>;
type DesktopOpenAction = Rc<dyn Fn() -> futures::future::LocalBoxFuture<'static, bool> + 'static>;

/// Shell-owned carrier fanout. It stores only the newest fixed-size update
/// presentation; listener ownership is bounded by live Desktop windows and
/// released through the subscription disposer.
struct ShellDesktopUpdateBridge {
    channels: Option<Rc<dyn DesktopChannelBridge>>,
    presentation: RefCell<DesktopUpdatePresentation>,
    listeners: Rc<RefCell<Vec<(u64, DesktopUpdateListener)>>>,
    next_listener: Cell<u64>,
    open_action: DesktopOpenAction,
}

impl ShellDesktopUpdateBridge {
    fn new(
        channels: Option<Rc<dyn DesktopChannelBridge>>,
        initial: DesktopUpdatePresentation,
        open_action: DesktopOpenAction,
    ) -> Self {
        Self {
            channels,
            presentation: RefCell::new(initial),
            listeners: Rc::new(RefCell::new(Vec::new())),
            next_listener: Cell::new(0),
            open_action,
        }
    }

    fn publish(&self, presentation: DesktopUpdatePresentation) {
        *self.presentation.borrow_mut() = presentation.clone();
        for (_, listener) in self.listeners.borrow().iter() {
            listener(presentation.clone());
        }
    }

    fn publish_channel_configuration(&self, channel: &DesktopChannelState) {
        let mut presentation = self.presentation.borrow().clone();
        presentation.configuration_error = channel.error;
        self.publish(presentation);
    }

    fn open_result(&self) -> futures::future::LocalBoxFuture<'static, bool> {
        (self.open_action)()
    }
}

impl DesktopUpdateBridge for ShellDesktopUpdateBridge {
    fn channels(&self) -> Option<Rc<dyn DesktopChannelBridge>> {
        self.channels.clone()
    }

    fn status(&self) -> BridgeReply<DesktopUpdatePresentation> {
        let presentation = self.presentation.borrow().clone();
        Box::pin(async move { presentation })
    }

    fn open(&self) -> BridgeReply<()> {
        let open = self.open_result();
        Box::pin(async move {
            let _ = open.await;
        })
    }

    fn subscribe(&self, listener: DesktopUpdateListener) -> Unsubscribe {
        let id = self.next_listener.get().saturating_add(1);
        self.next_listener.set(id);
        self.listeners.borrow_mut().push((id, listener));
        let listeners = self.listeners.clone();
        Box::new(move || {
            listeners
                .borrow_mut()
                .retain(|(candidate, _)| *candidate != id);
        })
    }
}

struct DesktopCarrierSubscriptions {
    channel: Option<Unsubscribe>,
    update: Option<Unsubscribe>,
}

impl Drop for DesktopCarrierSubscriptions {
    fn drop(&mut self) {
        if let Some(unsubscribe) = self.channel.take() {
            unsubscribe();
        }
        if let Some(unsubscribe) = self.update.take() {
            unsubscribe();
        }
    }
}

struct FileOperationState {
    kind: FileOperationKind,
    target: String,
    draft: String,
}

#[derive(Clone, Debug, PartialEq)]
struct FileContextMenuState {
    path: String,
    directory: bool,
    x: f32,
    y: f32,
}

enum SettingsOnboardingMount {
    Welcome {
        entity: Entity<WelcomeNotice>,
    },
    DeepSeek {
        entity: Entity<DeepSeekOnboardingDialog>,
        _subscription: Subscription,
    },
}

impl SettingsOnboardingMount {
    fn id(&self) -> &'static str {
        match self {
            Self::Welcome { .. } => "welcome-notice",
            Self::DeepSeek { .. } => "deepseek-official",
        }
    }
}

/// One ordered onboarding persistence write. `patch` merges into the
/// `ui-settings-account` progress; `preferences` carries the active chat and
/// developer-tool values a completion must persist before its done marker,
/// mirroring the oracle `onboarding-state.ts` serialized write pipeline.
struct OnboardingWrite {
    patch: Value,
    preferences: Option<(String, String, bool)>,
}

struct AccountSignInChoice {
    account: Entity<AccountUi>,
}

impl Render for AccountSignInChoice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.account
            .update(cx, |ui, cx| ui.render_shell_overlay(window, cx))
    }
}

type WelcomeListener = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct NativeWelcomeScopeInner {
    snapshot: Option<WelcomeScopeSnapshot>,
    revision: Option<u64>,
    listeners: BTreeMap<u64, WelcomeListener>,
    next_listener: u64,
}

/// Thread-safe native owner of the oracle `configForms.get("ui-settings-general")`
/// scope. It revision-fences writes, folds successful namespace views into its
/// held snapshot, and awaits a recovery describe before settling a refusal.
#[derive(Clone)]
struct NativeWelcomeSettingsScope {
    bridge: HostBridge,
    events: mpsc::Sender<HostEvent>,
    inner: Arc<std::sync::Mutex<NativeWelcomeScopeInner>>,
}

impl NativeWelcomeSettingsScope {
    fn new(bridge: HostBridge, events: mpsc::Sender<HostEvent>) -> Arc<Self> {
        let scope = Arc::new(Self {
            bridge,
            events,
            inner: Arc::new(std::sync::Mutex::new(NativeWelcomeScopeInner {
                snapshot: Some(WelcomeScopeSnapshot::Loading),
                ..NativeWelcomeScopeInner::default()
            })),
        });
        scope.refresh();
        scope
    }

    async fn rpc(
        bridge: &HostBridge,
        method: &'static str,
        args: Value,
    ) -> Result<Value, HostRpcError> {
        let Some(backend) = bridge.backend.clone() else {
            return Err(HostRpcError::transport("desktop backend is unavailable"));
        };
        bridge
            .runtime
            .spawn(async move { host_rpc_named_typed(&backend, method, args).await })
            .await
            .map_err(|error| HostRpcError::transport(format!("Host task failed: {error}")))?
    }

    fn publish(&self, snapshot: WelcomeScopeSnapshot, revision: Option<u64>) {
        let listeners = {
            let mut inner = self.inner.lock().unwrap();
            inner.snapshot = Some(snapshot);
            inner.revision = revision;
            inner.listeners.values().cloned().collect::<Vec<_>>()
        };
        for listener in listeners {
            listener();
        }
    }

    fn apply_describe(&self, result: Result<Value, HostRpcError>) {
        let row = result.ok().and_then(|describe| {
            if !HarnessShell::wire_json_allowed(&describe) {
                return None;
            }
            describe
                .get("namespaces")
                .and_then(Value::as_array)
                .and_then(|namespaces| {
                    namespaces.iter().find(|row| {
                        row.get("ns").and_then(Value::as_str)
                            == Some(WELCOME_NOTICE_SETTINGS_NAMESPACE)
                    })
                })
                .cloned()
        });
        if let Some(row) = row {
            let value = row.get("value").cloned().unwrap_or_else(|| json!({}));
            let revision = row.get("revision").and_then(Value::as_u64);
            self.publish(WelcomeScopeSnapshot::Ready(Some(value)), revision);
        } else {
            self.publish(WelcomeScopeSnapshot::Unavailable, None);
        }
    }

    fn refresh(&self) {
        if self.bridge.backend.is_none() {
            self.publish(WelcomeScopeSnapshot::Unavailable, None);
            return;
        }
        let scope = self.clone();
        self.bridge.runtime.spawn(async move {
            let result = Self::rpc(&scope.bridge, "settings/describe", json!({})).await;
            scope.apply_describe(result);
        });
    }
}

#[async_trait]
impl WelcomeSettingsScope for NativeWelcomeSettingsScope {
    fn snapshot(&self) -> WelcomeScopeSnapshot {
        self.inner
            .lock()
            .unwrap()
            .snapshot
            .clone()
            .unwrap_or(WelcomeScopeSnapshot::Loading)
    }

    fn subscribe(&self, listener: Arc<dyn Fn() + Send + Sync>) -> models_join::Subscription {
        let mut inner = self.inner.lock().unwrap();
        let id = inner.next_listener;
        inner.next_listener = inner.next_listener.saturating_add(1);
        inner.listeners.insert(id, listener);
        let inner = self.inner.clone();
        models_join::Subscription::new(move || {
            if let Ok(mut inner) = inner.lock() {
                inner.listeners.remove(&id);
            }
        })
    }

    async fn set(&self, field: &str, value: &str) -> anyhow::Result<()> {
        let revision = self.inner.lock().unwrap().revision;
        let ops = json!([{ "op": "set", "path": [field], "value": value }]);
        let args = settings_mutate_args(WELCOME_NOTICE_SETTINGS_NAMESPACE, ops, revision);
        let result = Self::rpc(&self.bridge, "settings/mutate", args).await;
        let result_view = result.ok();
        let accepted = result_view.as_ref().and_then(|view| {
            if !HarnessShell::wire_json_allowed(view)
                || view.get("ns").and_then(Value::as_str) != Some(WELCOME_NOTICE_SETTINGS_NAMESPACE)
            {
                return None;
            }
            let section = view.get("value").cloned().unwrap_or_else(|| json!({}));
            let revision = view.get("revision").and_then(Value::as_u64);
            Some((section, revision))
        });
        if let Some((section, revision)) = accepted {
            if let Some(view) = result_view {
                let _ = self.events.send(HostEvent {
                    method: "settings/mutate",
                    result: Ok(view),
                });
            }
            self.publish(WelcomeScopeSnapshot::Ready(Some(section)), revision);
            return Ok(());
        }

        // A conflict is expected concurrent-write state. Even for transport or
        // malformed-result failures, settle only after the same recovery read so
        // the notice never claims acknowledgement from an unobserved write.
        let recovery = Self::rpc(&self.bridge, "settings/describe", json!({})).await;
        if let Ok(describe) = &recovery {
            let _ = self.events.send(HostEvent {
                method: "settings/describe",
                result: Ok(describe.clone()),
            });
        }
        self.apply_describe(recovery);
        Ok(())
    }
}

struct NativeCredentialOnboardingHost {
    bridge: HostBridge,
    store: Arc<ModelsSettingsStore>,
    account: Entity<AccountUi>,
    use_api_key: Rc<RefCell<Option<Rc<dyn Fn(&mut Window, &mut App)>>>>,
}

impl CredentialOnboardingHost for NativeCredentialOnboardingHost {
    fn reload_models(&self) {
        let load = self.store.load();
        self.bridge.runtime.spawn(async move {
            load.refresh.await;
            let _ = load.completion.await;
        });
    }

    fn store_credential(
        &self,
        reference: String,
        value: String,
    ) -> ModelsReply<Result<(), String>> {
        let bridge = self.bridge.clone();
        Box::pin(async move {
            bridge
                .rpc_local_object(
                    "credentials/set",
                    json!({ "ref": reference, "value": value }),
                )
                .await
                .map(|_| ())
                .map_err(|error| error.message)
        })
    }

    fn remove_credential(&self, reference: String) -> ModelsReply<Result<(), String>> {
        let bridge = self.bridge.clone();
        Box::pin(async move {
            bridge
                .rpc_local_object("credentials/unset", json!({ "ref": reference }))
                .await
                .map(|_| ())
                .map_err(|error| error.message)
        })
    }

    fn api_key_save_click(&self) {}

    fn sign_in_choice(
        &self,
        _complete: Rc<dyn Fn(&mut App)>,
        use_api_key: Rc<dyn Fn(&mut Window, &mut App)>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<gpui::AnyView> {
        *self.use_api_key.borrow_mut() = Some(use_api_key);
        let account = self.account.clone();
        Some(
            cx.new(move |_| AccountSignInChoice {
                account: account.clone(),
            })
            .into(),
        )
    }
}

/// Owner-retained focus identity for the sidebar More menu. Handles live for
/// the shell and the entry map is retained only for currently registered panels,
/// so pin/unpin churn cannot accumulate stale focus objects.
struct SidebarMoreFocus {
    anchor: FocusHandle,
    browse: FocusHandle,
    create: FocusHandle,
    entries: HashMap<String, EntryFocusHandles>,
}

/// Native occupant identity for the `sidebar.panellist.actions` list slot.
/// The bundled native shell statically mounts entry customization, mirroring
/// the web bundle patch; keeping the registration list explicit makes
/// `has_entry_actions` a reflection of composition rather than a constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SidebarPanelActionsOccupant {
    EntryCustomization,
}
const MANUAL_FILE_WORKSPACE_KEY: &str = "manual";
const UNRESOLVED_FILE_WORKSPACE_KEY: &str = "unresolved";

#[derive(Clone, Debug)]
struct RightFloatDrag {
    pane_id: String,
    origin_x: f32,
    origin_y: f32,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    resize: bool,
}

#[derive(Clone, Debug)]
struct RightTabDrag {
    key: String,
    pane_id: String,
    origin_x: f32,
    origin_y: f32,
    x: f32,
    y: f32,
}

fn native_subagent_mode(value: Option<&str>) -> SubagentMode {
    match value {
        Some("one-shot") => SubagentMode::OneShot,
        Some("external") => SubagentMode::External,
        Some("continuable") => SubagentMode::Continuable,
        _ => SubagentMode::Unknown,
    }
}

fn native_subagent_projection_state(state: api::ProjectionLoadState) -> SubagentProjectionState {
    match state {
        api::ProjectionLoadState::Idle => SubagentProjectionState::Idle,
        api::ProjectionLoadState::Loading => SubagentProjectionState::Loading,
        api::ProjectionLoadState::Ready => SubagentProjectionState::Ready,
        api::ProjectionLoadState::MigrationRequired => SubagentProjectionState::MigrationRequired,
        api::ProjectionLoadState::Error => SubagentProjectionState::Error,
    }
}

fn native_subagent_catalogs_and_summaries(
    list: &api::SessionListState,
) -> (SubagentCatalogs, SubagentSummaries) {
    let summaries: SubagentSummaries = list
        .by_id
        .iter()
        .map(|(id, summary)| {
            let projections = summary.projection_values.clone().unwrap_or_default();
            let token_usage = projections
                .get("tokenUsage")
                .and_then(Value::as_object)
                .map(|usage| dsh_client_ui_subagent::units::u156a::TokenUsage {
                    uncached_input_tokens: usage
                        .get("uncachedInputTokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    output_tokens: usage
                        .get("outputTokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    cache_read_tokens: usage
                        .get("cacheReadTokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    cache_write_tokens: usage
                        .get("cacheWriteTokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                });
            let subagent_timing = projections
                .get("subagentTiming")
                .and_then(Value::as_object)
                .map(
                    |timing| dsh_client_ui_subagent::units::u156a::SubagentTiming {
                        settled_ms: timing.get("settledMs").and_then(Value::as_i64).unwrap_or(0),
                        active: timing.get("active").and_then(Value::as_object).and_then(
                            |active| {
                                Some(dsh_client_ui_subagent::units::u156a::ActiveTurnTiming {
                                    since: active.get("since").and_then(Value::as_i64)?,
                                    through: active.get("through").and_then(Value::as_i64)?,
                                })
                            },
                        ),
                        last_turn_completed: timing
                            .get("lastTurnCompleted")
                            .and_then(Value::as_bool),
                    },
                );
            (
                id.as_str().to_owned(),
                SubagentPanelSessionSummary {
                    id: id.as_str().to_owned(),
                    title: summary.title.clone(),
                    updated_at: summary.updated_at,
                    running: summary.running,
                    format_status: summary.format_status.map(|status| match status {
                        api::SessionFormatStatus::Current => SubagentFormatStatus::Current,
                        api::SessionFormatStatus::MigrationRequired => {
                            SubagentFormatStatus::MigrationRequired
                        }
                    }),
                    parent_id: summary.parent_id.as_ref().map(|id| id.as_str().to_owned()),
                    origin: summary.origin.map(|_| SubagentSessionOrigin::Subagent),
                    projection_values: dsh_client_ui_subagent::units::u156a::SummaryProjections {
                        token_usage,
                        subagent_timing,
                    },
                },
            )
        })
        .collect();
    let catalogs: SubagentCatalogs = list
        .projections_by_session
        .iter()
        .map(|(parent, projection)| {
            let entries = projection
                .values
                .get("subagentCatalog")
                .and_then(Value::as_array)
                .map(|rows| {
                    rows.iter()
                        .filter_map(|row| {
                            let object = row.as_object()?;
                            let id = object.get("id").and_then(Value::as_str)?.to_owned();
                            let activity =
                                if summaries.get(&id).is_some_and(|summary| summary.running) {
                                    SubagentActivity::Running
                                } else {
                                    SubagentActivity::Inactive
                                };
                            Some(SubagentCatalogRow {
                                id,
                                created_at: object
                                    .get("createdAt")
                                    .and_then(Value::as_i64)
                                    .unwrap_or(0),
                                mode: native_subagent_mode(
                                    object.get("mode").and_then(Value::as_str),
                                ),
                                label: object
                                    .get("label")
                                    .and_then(Value::as_str)
                                    .map(str::to_owned),
                                name: object
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .map(str::to_owned),
                                activity,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            (
                parent.as_str().to_owned(),
                SubagentCatalogSnapshot {
                    state: native_subagent_projection_state(projection.state),
                    error: projection
                        .error
                        .as_ref()
                        .map(|error| format!("{}: {}", error.code, error.message)),
                    entries,
                },
            )
        })
        .collect();
    (catalogs, summaries)
}

struct HarnessShell {
    sidebar_open: bool,
    sidebar_state: SidebarState,
    sidebar_panels: Vec<SidebarPanelMetadata>,
    sidebar_panel_actions: Vec<SidebarPanelActionsOccupant>,
    sidebar_more_focus: SidebarMoreFocus,
    sidebar_dispatch: sidebar_shell::Dispatch,
    settings_state: SettingsShellState,
    settings_document: SettingsDocumentState,
    settings_desktop_update: DesktopUpdateView,
    settings_desktop_channel: DesktopChannelSource,
    desktop_channel_bridge: Rc<DesktopChannelFileBridge>,
    desktop_update_bridge: Rc<ShellDesktopUpdateBridge>,
    desktop_channel_menu_open: bool,
    desktop_channel_notice_timer: Option<u64>,
    desktop_update_source: DesktopUpdateSource,
    desktop_carrier_subscriptions: DesktopCarrierSubscriptions,
    settings_nav_scroll: ScrollHandle,
    settings_options_scroll: ScrollHandle,
    settings_dispatch: settings_shell::Dispatch,
    settings_onboarding_registry: settings_shell::SettingsOnboardingRegistry,
    onboarding_mount: Option<SettingsOnboardingMount>,
    onboarding_use_api_key: Rc<RefCell<Option<Rc<dyn Fn(&mut Window, &mut App)>>>>,
    onboarding_api_key_requested: bool,
    onboarding_write_active: Option<OnboardingWrite>,
    onboarding_write_queue: std::collections::VecDeque<OnboardingWrite>,
    onboarding_write_failed: Option<OnboardingWrite>,
    settings_sections: settings_composition::SettingsSectionRegistry,
    _settings_section_registrations: Vec<settings_composition::SettingsSectionRegistration>,
    settings_panel_focus: SettingsPanelFocus,
    settings_trigger_focus: FocusHandle,
    settings_previous_focus: Option<FocusHandle>,
    settings_focus_pending: bool,
    host_bridge: HostBridge,
    host_events: mpsc::Sender<HostEvent>,
    host_release_tracker: HostReleaseTracker,
    settings_values: BTreeMap<String, Value>,
    welcome_settings_revision: Arc<AtomicU64>,
    settings_served: BTreeSet<String>,
    settings_loading: bool,
    settings_describe_rerun: bool,
    settings_describe_generation: u64,
    settings_writable: bool,
    settings_error: Option<String>,
    language_menu_open: bool,
    theme_runtime: Arc<ThemeRuntime>,
    appearance_row: Entity<ThemeAppearanceRow>,
    font_settings_group: Entity<FontSettingsGroup>,
    transcript_settings: Entity<TranscriptViewRowView>,
    enter_behavior_row: Entity<EnterBehaviorRow>,
    theme_snapshot: ThemeSnapshot,
    default_text_family: String,
    default_code_family: String,
    settings_descriptor_ready: bool,
    permission_directory: PermissionDirectory<String>,
    permission_connection_generation: u64,
    permission_picker: Entity<PermissionPicker>,
    permission_session_picker: Entity<PermissionPicker>,
    model_picker: Entity<ModelPicker>,
    model_catalog: Option<ModelCatalog>,
    model_catalog_status: ModelDirectoryStatus,
    model_catalog_error: Option<String>,
    model_catalog_generation: u64,
    model_selection_generation: u64,
    model_selection_pending: Option<ModelSelection>,
    permission_error: Option<String>,
    permission_descriptor_error: Option<String>,
    permission_refresh_after_pending: bool,
    permission_invalidation_pending: Arc<AtomicBool>,
    settings_invalidation_pending: Arc<AtomicBool>,
    models_store: Arc<ModelsSettingsStore>,
    settings_account_section: Option<SettingsSectionRegistration>,
    _browser_settings_report: BrowserActivationReport,
    account_watch: Option<remote::NativeAccountWatch>,
    notification_client: NotificationClient,
    notice_stack: Entity<NoticeStack>,
    _notice_store_subscription: NoticeSubscription,
    account_state: Option<Value>,
    account_profile: Option<AccountQuery<AccountProfileUi>>,
    account_balance: Option<AccountQuery<AccountBalanceUi>>,
    account_stream_failed: bool,
    account_generation: u64,
    account_detail_generations: HashMap<&'static str, u64>,
    account_opened_attempt: Option<String>,
    account_returned_attempt: Option<String>,
    account_requests: HashMap<&'static str, u64>,
    agent_preset_section_controller: AgentPresetSectionController,
    agent_preset_section: Entity<AgentPresetSectionView>,
    agent_preset_seat_controller: AgentPresetSeatController,
    agent_preset_seat: Entity<AgentPresetSeatView>,
    agent_preset_roster_controller: AgentPresetSettingsController,
    agent_preset_stage: SharedStage,
    agent_preset_current_session: Rc<RefCell<Option<SeatSession>>>,
    agent_preset_developer_tools: AgentPresetSnapshotStore<bool>,
    agent_preset_form: AgentPresetSnapshotStore<PresetFormSnapshot>,
    agent_preset_reconcile_requested: Rc<Cell<u64>>,
    agent_preset_reconcile_running: Rc<Cell<bool>>,
    _agent_preset_section_observation:
        dsh_client_ui_agent_preset::units::u154b::gpui_bind::StoreObservation,
    _agent_preset_seat_observation:
        dsh_client_ui_agent_preset::units::u154b::gpui_bind::StoreObservation,
    _agent_preset_roster_observation:
        dsh_client_ui_agent_preset::units::u154b::gpui_bind::StoreObservation,
    models_section: Entity<NativeModelsSection>,
    account_ui: Entity<AccountUi>,
    agent_presets: Option<Value>,
    plugin_manager_surface: Entity<plugin_manager::PluginManagerSurface>,
    plugin_bundles: Option<Value>,
    remote_connection_probe_started: bool,
    remote_connection_available: bool,
    remote_connection: Option<Arc<RemoteConnectionComposition>>,
    remote_connection_pairing: Arc<std::sync::Mutex<Option<RemoteOutcome<PairingRequestsValue>>>>,
    remote_connection_pairing_task: Option<tokio::task::JoinHandle<()>>,
    remote_connection_clipboard_sender: ClipboardWriteSender,
    remote_connection_clipboard_receiver: ClipboardWriteReceiver,
    _remote_connection_unsubscribers: Vec<Box<dyn Fn() + Send + Sync>>,
    connection_indicator: Option<ConnectionIndicatorState>,
    developer_tools: bool,
    session_log_upload: bool,
    action_cards_enabled: bool,
    sidebar_width: f32,
    sidebar_drag: Option<(f32, f32)>,
    right_split_drag: Option<(f32, f32)>,
    right_float_drag: Option<RightFloatDrag>,
    right_tab_drag: Option<RightTabDrag>,
    right_strip_scrolls: HashMap<String, ScrollHandle>,
    last_viewport: f32,
    composer: Entity<InputBar>,
    composer_placeholder_mode: ComposerPlaceholderMode,
    composer_submitting: bool,
    composer_submit_gate: Rc<Cell<bool>>,
    composer_focus_key: Option<String>,
    composer_attachment_view: Entity<AttachmentView>,
    composer_attachment_projection_key: String,
    _composer_attachment_view_events: Subscription,
    composer_controller: Option<ConversationController>,
    composer_attachment_ids: Vec<String>,
    composer_attachment_session: Option<String>,
    composer_uploads: DraftFileUploads,
    composer_upload_rx: mpsc::Receiver<()>,
    composer_upload_tx: mpsc::Sender<()>,
    _composer_upload_subscription:
        Option<dsh_client_ui_conversation::units::u119a::SnapshotSubscription>,
    composer_upload_denied: bool,
    remote_access_state: Arc<dsh_api_remote_access::units::u009a::ClientAccessState>,
    remote_access_ready: bool,
    remote_access_started: bool,
    remote_access_uplink: Option<tokio::sync::mpsc::UnboundedSender<Value>>,
    composer_claim: Option<NativeCommandDescriptor>,
    composer_stats_open: ComposerStatsOpen,
    composer_stats_mode: PerformanceUsageMode,
    composer_stats_dispatch: StatsPillDispatch,
    stop_sequence: stop_sequence::StopSequence,
    stop_sequence_ms: Arc<AtomicU64>,
    composer_attachments: Vec<NativeComposerAttachment>,
    native_composer_attachment_session: Option<String>,
    command_catalog: BTreeMap<String, Vec<NativeCommandDescriptor>>,
    command_catalog_loading: BTreeSet<String>,
    skill_catalog: BTreeMap<String, Vec<NativeSkillEntry>>,
    skill_catalog_loading: BTreeSet<String>,
    command_menu_candidates: Rc<
        RefCell<
            Vec<(
                NativeCommandDescriptor,
                dsh_client_ui_input_trigger::units::u141b::TriggerHit,
            )>,
        >,
    >,
    command_menu_highlight: usize,
    command_menu_dismissed: Option<(usize, String)>,
    reference_menu: Rc<RefCell<Option<NativeReferenceMenu>>>,
    reference_menu_highlight: usize,
    reference_menu_dismissed: Option<(usize, String)>,
    reference_menu_drilled: Option<(usize, String)>,
    reference_menu_generation: u64,
    context_meter: ContextMeterState,
    context_meter_dispatch: ContextMeterDispatch,
    running_clock_active: Cell<bool>,
    workspace_browser: Entity<WorkspaceBrowser>,
    workspace_picker: Option<Entity<WorkspacePicker>>,
    workspace_picker_subscription: Option<Subscription>,
    workspace_picker_open: bool,
    pending_workspace_id: Option<String>,
    hero_dispatch: Rc<dyn Fn(HeroGesture, &mut Window, &mut App)>,
    right_sidebar: Entity<SidebarRightView>,
    workspace_snapshot: BrowserSnapshot,
    workspace_view_store: WorkspaceViewStore,
    workspace_dirty: bool,
    workspace_notice: Option<String>,
    workspace_notice_generation: u64,
    workspace_notice_timer: Option<Task<()>>,
    session_rename_dialog: Entity<SessionRenameView>,
    workspace_dialogs: Entity<WorkspaceDialogsView>,
    archive_confirm_dialog: Entity<SessionArchiveConfirmView>,
    workspace_toast: Entity<WorkspaceToastView>,
    workspace_toast_seq: u64,
    workspace_search_request: u64,
    workspace_invalidation_key: usize,
    workspace_search_cancel: Option<api::CancelToken>,
    directory_picker: LocalDirectoryPicker,
    workspace_action_busy: bool,
    toggle_focus: FocusHandle,
    new_session_focus: FocusHandle,
    terminal_focus: FocusHandle,
    terminal_rename_focus: FocusHandle,
    terminal_rename: Option<(String, String, String)>,
    terminal_sidebar: SidebarRightController,
    terminals: Option<Arc<ClientTerminals>>,
    terminal_views: HashMap<(String, String), Arc<TerminalView>>,
    terminal_presentations: HashMap<(String, String), TerminalPresentation>,
    terminal_layouts: HashMap<String, SidebarRightLayout>,
    terminal_watches: HashMap<String, TerminalRosterWatch>,
    terminal_roster_sender: mpsc::Sender<(String, Vec<WebTerminalInfo>)>,
    terminal_roster_receiver: mpsc::Receiver<(String, Vec<WebTerminalInfo>)>,
    terminal_agent_controlled: HashMap<String, BTreeSet<String>>,
    terminal_shells: Vec<HostTerminalShell>,
    terminal_shells_requested: bool,
    terminal_shells_generation: u64,
    terminal_shell_cancellation: Option<TerminalCancelToken>,
    terminal_shell_menu_open: bool,
    terminal_selected_shell: Option<String>,
    terminal_error: Option<String>,
    terminal_scrolls: HashMap<(String, String), ScrollHandle>,
    terminal_pump_started: bool,
    browser_store: SharedBrowserStore,
    browser_views: HashMap<String, Entity<BrowserTabView>>,
    right_tab_menu: Option<String>,
    right_more_menu_open: bool,
    right_unpinned_guide_entries: BTreeSet<String>,
    runtime: Entity<ChatRuntime>,
    session_view: NativeSessionView,
    header_menu: Option<NativeHeaderMenu>,
    session_panel_state: SessionPanelState,
    trajectory_table: Entity<TrajectoryTable>,
    pending_trajectory_inspect_call_id: Option<String>,
    session_open_target: Entity<OpenTargetButton>,
    usage_open_turns: BTreeSet<u32>,
    usage_toggle_suppressions: TurnUsageToggleSuppressions,
    copied_turn: Option<(u32, u64)>,
    backend_revision: u64,
    transcript_list: ListState,
    transcript_scrolled_up: bool,
    transcript_limits: ResidencyLimits,
    compaction_interactions: RefCell<BTreeMap<u64, CompactionInteractionState>>,
    compaction_cancellations: RefCell<BTreeMap<(u64, u64), CompactionCancellation>>,
    system_prompt_open_rows: RefCell<BTreeSet<String>>,
    process_open_rows: RefCell<VecDeque<String>>,
    skill_rows: BTreeMap<String, Entity<SkillRow>>,
    sidebar_scroll: ScrollHandle,
    _central_effects: CentralWorkflowEffects,
    central_engine: CentralConversationEngine,
    workflow_panels: HashMap<String, Entity<WorkflowRunPanel>>,
    session_id: SessionId,
    pending_navigations: Rc<RefCell<Vec<SubagentAddress>>>,
    session_panel_subagents: Option<(String, Entity<SubagentsSectionView>)>,
    files_open: bool,
    files_navigator: Entity<FilesNavigatorView>,
    document_preview: Entity<DocumentPreview>,
    open_target: Entity<OpenTargetButton>,
    session_open_path_cell: Rc<RefCell<Option<String>>>,
    open_toast: Entity<OpenInAppToast>,
    open_toast_source: Rc<OpenInAppToastSource>,
    workspace: Option<Arc<WorkspaceBackend>>,
    workspace_watch: Option<WorkspaceFileWatch>,
    workspace_watch_generation: u64,
    manual_workspace: Result<Arc<WorkspaceBackend>, String>,
    file_workspace_key: Option<String>,
    file_workspace_generation: u64,
    workspace_error: Option<String>,
    workspace_truncated: bool,
    workspace_status: Option<String>,
    base_entries: Vec<WorkspaceEntry>,
    files_query: String,
    files_search_excluded_paths: Vec<String>,
    files_search_include_hidden: bool,
    files_search_respect_gitignore: bool,
    loaded_dirs: BTreeSet<String>,
    scan_generation: u64,
    scan_in_flight: bool,
    scan_pending: bool,
    search_generation: u64,
    search_in_flight: bool,
    pending_search: Option<String>,
    document_generation: u64,
    document_in_flight: bool,
    document_poll_in_flight: bool,
    pending_document_load: bool,
    selected_file: Option<String>,
    preview_definitions: Vec<DocumentPreviewDefinition>,
    active_preview_id: Option<String>,
    preview_tab: TextTabState,
    preview_zoom: ZoomPreference,
    operation: Option<FileOperationState>,
    operation_focus: FocusHandle,
    file_context_menu: Option<FileContextMenuState>,
    open_apps: Vec<String>,
    open_path_cell: Rc<RefCell<Option<String>>>,
    open_execute: Execute,
    open_report: Report,
    session_open_execute: Execute,
    session_open_report: Report,
    runtime_handle: tokio::runtime::Handle,
    shortcut_system: shortcuts::ShortcutSystem,
    shortcut_reference: Entity<ReferenceView>,
    shortcut_projection: Option<u64>,
    shortcut_settlements: Vec<(ShortcutWrite, shortcut_ui::SaveResult)>,
    shortcut_open_requested: bool,
    shortcut_recording_acknowledge: bool,
    shortcut_recording_active: bool,
    shortcut_held: BTreeSet<String>,
    _shortcut_registry_unsubscribe: Box<dyn Fn() + Send + Sync>,
    _subscriptions: Vec<Subscription>,
}

type HarnessSectionRender = for<'cx> fn(
    &mut HarnessShell,
    &mut Window,
    &mut Context<'cx, HarnessShell>,
) -> gpui::AnyElement;

fn harness_section_factory(render: HarnessSectionRender) -> SettingsSectionFactory {
    Rc::new(move |host, window, section_cx| {
        let shell = host
            .downcast_mut::<HarnessShell>()
            .expect("settings section factory host is the GPUI shell");
        let cx = section_cx
            .downcast_mut::<Context<'static, HarnessShell>>()
            .expect("settings section factory context is the GPUI shell context");
        render(shell, window, cx)
    })
}

fn localized_section_label(resolve: impl Fn(Locale) -> String + 'static) -> SettingsSectionLabel {
    SettingsSectionLabel::Localized(Rc::new(resolve))
}

fn render_general_settings_section(
    shell: &mut HarnessShell,
    _: &mut Window,
    cx: &mut Context<'_, HarnessShell>,
) -> gpui::AnyElement {
    shell.general_settings_body(cx).into_any_element()
}

fn render_models_settings_section(
    shell: &mut HarnessShell,
    _: &mut Window,
    cx: &mut Context<'_, HarnessShell>,
) -> gpui::AnyElement {
    shell.models_settings_body(cx).into_any_element()
}

fn render_plugins_settings_section(
    shell: &mut HarnessShell,
    _: &mut Window,
    cx: &mut Context<'_, HarnessShell>,
) -> gpui::AnyElement {
    shell.simple_settings_body("plugins", cx).into_any_element()
}

/// Oracle desktop-onboarding completion rules (`onboarding-state.ts`
/// `finish`): an office completion collapses the process, a skip keeps the
/// standard process, and a development completion keeps the selected process
/// while switching usage detailed and enabling developer tools.
fn derive_onboarding_completion(
    outcome: &str,
    purpose: Option<&str>,
    current_process: Option<&str>,
) -> (String, String, bool) {
    let office = outcome == "completed" && purpose == Some("office");
    let development = outcome == "completed" && !office;
    let process = if office {
        "compact".to_owned()
    } else if outcome == "skipped" {
        "standard".to_owned()
    } else {
        current_process
            .map(str::to_owned)
            .unwrap_or_else(|| "standard".to_owned())
    };
    let usage = if development { "detailed" } else { "compact" }.to_owned();
    (process, usage, development)
}

fn render_agent_presets_settings_section(
    shell: &mut HarnessShell,
    window: &mut Window,
    cx: &mut Context<'_, HarnessShell>,
) -> gpui::AnyElement {
    let state = HarnessShell::agent_preset_view_state(
        &shell.agent_preset_section_controller.store().snapshot(),
    );
    shell.agent_preset_section.update(cx, |view, cx| {
        view.update(state, shell.developer_tools, window, cx);
    });
    shell.agent_preset_section.clone().into_any_element()
}

fn render_remote_connection_settings_section(
    shell: &mut HarnessShell,
    _: &mut Window,
    cx: &mut Context<'_, HarnessShell>,
) -> gpui::AnyElement {
    shell.remote_connection_settings_body(cx).into_any_element()
}

fn render_account_settings_section(
    shell: &mut HarnessShell,
    window: &mut Window,
    cx: &mut Context<'_, HarnessShell>,
) -> gpui::AnyElement {
    shell
        .account_ui
        .update(cx, |ui, cx| ui.render_section(window, cx))
}

fn register_account_settings_section(
    registry: &SettingsSectionRegistry,
) -> SettingsSectionRegistration {
    registry.register(SettingsSectionContribution::new(
        "account",
        -10,
        localized_section_label(|locale| {
            account_copy(locale, "nav").unwrap_or("Account").to_owned()
        }),
        harness_section_factory(render_account_settings_section),
    ))
}

/// Commit the native product assembly's settings sections to the dynamic
/// ledger. Ordering mirrors the web roster exactly, including the Plugins
/// navigation entry between Models and Agent Presets; feature pages remain in
/// their feature-owned renderers behind type-erased factories.
fn register_product_settings_sections(
    registry: &SettingsSectionRegistry,
) -> Vec<SettingsSectionRegistration> {
    vec![
        registry.register(SettingsSectionContribution::new(
            "general",
            0,
            localized_section_label(|locale| {
                settings_shell::copy(locale, "general.nav").to_owned()
            }),
            harness_section_factory(render_general_settings_section),
        )),
        registry.register(SettingsSectionContribution::new(
            "models",
            10,
            localized_section_label(|locale| ModelsCopy(locale).text("nav")),
            harness_section_factory(render_models_settings_section),
        )),
        registry.register(SettingsSectionContribution::new(
            "plugins",
            15,
            localized_section_label(|locale| plugin_copy(locale.code(), "settingsEntry", &[])),
            harness_section_factory(render_plugins_settings_section),
        )),
        registry.register(SettingsSectionContribution::new(
            "agent-presets",
            20,
            localized_section_label(|locale| AgentPresetCopy::new(locale).t("nav").to_string()),
            harness_section_factory(render_agent_presets_settings_section),
        )),
        registry.register(SettingsSectionContribution::new(
            "remote-connection",
            25,
            localized_section_label(|locale| {
                remote_connection::remote_connection_copy(locale.code(), "title").to_owned()
            }),
            harness_section_factory(render_remote_connection_settings_section),
        )),
    ]
}

fn remote_qr_element(value: &str, dark: gpui::Hsla, light: gpui::Hsla) -> gpui::AnyElement {
    let modules = qr::encode_qr_modules(value).unwrap_or_default();
    gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let size = bounds.size.width.min(bounds.size.height);
            window.paint_quad(gpui::fill(
                gpui::Bounds::new(bounds.origin, gpui::size(size, size)),
                light,
            ));
            if modules.is_empty() {
                return;
            }
            let count = modules.len() as f32;
            let quiet = 4.0;
            let cell = f32::from(size) / (count + quiet * 2.0);
            for (row_index, row) in modules.iter().enumerate() {
                let mut column = 0usize;
                while column < row.len() {
                    if !row[column] {
                        column += 1;
                        continue;
                    }
                    let start = column;
                    while column < row.len() && row[column] {
                        column += 1;
                    }
                    window.paint_quad(gpui::fill(
                        gpui::Bounds::new(
                            gpui::point(
                                bounds.origin.x + px(cell * (start as f32 + quiet)),
                                bounds.origin.y + px(cell * (row_index as f32 + quiet)),
                            ),
                            gpui::size(px(cell * (column - start) as f32), px(cell)),
                        ),
                        dark,
                    ));
                }
            }
        },
    )
    .size(px(240.0))
    .flex_none()
    .into_any_element()
}

impl Drop for HarnessShell {
    fn drop(&mut self) {
        self.settings_desktop_channel.dispose();
        self.desktop_update_source.dispose();
    }
}

fn scaled_right_panel_widths(requested: [f32; 3], solved: f32) -> [f32; 3] {
    let total = requested.iter().sum::<f32>();
    if solved <= 0.0 || total <= 0.0 {
        return [0.0; 3];
    }
    let scale = solved / total;
    requested.map(|width| width * scale)
}

impl HarnessShell {
    fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        runtime: Entity<ChatRuntime>,
        host_bridge: HostBridge,
    ) -> Self {
        let runtime_handle = host_bridge.runtime.clone();
        let (host_events, host_rx) = mpsc::channel();
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            let system = appearance_from_window(window.appearance());
            this.theme_runtime.set_system_dark(system.is_dark());
            cx.update_global::<Theme, _>(|theme, _| theme.set_system_appearance(system));
            cx.notify();
        });
        let composer_submit_gate = Rc::new(Cell::new(true));
        let (composer_upload_tx, composer_upload_rx) = mpsc::channel();
        let initial_placeholder = cx.t(ns::CONVERSATION, "placeholder.hero");
        let composer = cx.new(|cx| {
            InputBar::new(
                InputBarProps {
                    facts: InputBarFacts {
                        live_input: true,
                        live_keyboard: true,
                        live_actions: true,
                        owner_placeholder: Some(initial_placeholder.clone()),
                        uploads_held_text: cx.t(ns::CONVERSATION, "file.stillUploading"),
                        column_width: 1_000.0,
                        ..InputBarFacts::default()
                    },
                    variant: InputBarVariant::Hero,
                    language: cx.global::<Catalog>().locale().code().into(),
                    render_slot: None,
                },
                window,
                cx,
            )
        });
        let composer_focus = composer.read(cx).editor().read(cx).focus_handle(cx);
        window.focus(&composer_focus);
        let composer_events = cx.subscribe_in(
            &composer,
            window,
            |this, _input, event, window, cx| match event {
                InputBarEvent::DraftChanged(draft) => {
                    this.command_menu_highlight = 0;
                    this.adjudicate_composer_space(draft, cx);
                    cx.notify();
                }
                InputBarEvent::ExternalFiles(paths) => {
                    this.intake_composer_paths(&paths, cx);
                }
                InputBarEvent::PasteFiles(files) => {
                    this.add_composer_draft_files(files.clone(), cx);
                }
                InputBarEvent::Submit { draft, mode, .. } => {
                    let trimmed = draft.trim();
                    if this.execute_claimed_command(trimmed.to_owned(), cx) {
                        return;
                    }
                    let command = trimmed
                        .strip_prefix('/')
                        .and_then(|line| line.split_whitespace().next())
                        .and_then(|name| {
                            let session_id = this.runtime.read(cx).active_session_id.clone()?;
                            this.command_catalog
                                .get(session_id.as_str())
                                .and_then(|commands| resolve_native_command(name, commands))
                                .cloned()
                        });
                    if let Some(command) = command {
                        let bare = trimmed.find(char::is_whitespace).is_none();
                        if bare && command.input.is_none() {
                            if !this.composer_attachment_ids.is_empty() {
                                let text = cx
                                    .t(ns::CONVERSATION, "command.attachmentsUnsupported")
                                    .to_string();
                                this.runtime.update(cx, |runtime, cx| {
                                    runtime.error = Some(text);
                                    cx.notify();
                                });
                                return;
                            }
                            this.execute_command_line(format!("/{}", command.name), true, cx);
                            return;
                        }
                    }
                    this.submit_composer_admission(draft.clone(), *mode, cx);
                }
                InputBarEvent::SteerQueue => this.steer_composer_queue(cx),
                InputBarEvent::UploadsHeld(text) => {
                    let text = text.to_string();
                    this.runtime.update(cx, |runtime, cx| {
                        runtime.error = Some(text);
                        cx.notify();
                    });
                }
                InputBarEvent::Stop => this.stop_composer(cx),
                InputBarEvent::RetryContinuation => this.retry_composer_continuation(cx),
                InputBarEvent::ToggleCommandMenu => {
                    let focus = this.composer.read(cx).editor().read(cx).focus_handle(cx);
                    window.focus(&focus);
                    this.toggle_composer_command_menu(cx);
                }
                InputBarEvent::CommandMenuKey(key) => {
                    this.handle_command_menu_key(key, cx);
                }
                InputBarEvent::Escape(escape) => {
                    let key_event = KeyDownEvent {
                        keystroke: gpui::Keystroke {
                            key: "escape".into(),
                            key_char: None,
                            modifiers: gpui::Modifiers {
                                control: escape.control,
                                alt: escape.alt,
                                shift: escape.shift,
                                platform: escape.platform,
                                function: false,
                            },
                        },
                        is_held: escape.held,
                    };
                    this.escape_key_down(&key_event, window, cx);
                }
                InputBarEvent::RequestWorkspace => this.toggle_workspace_picker(window, cx),
            },
        );
        let workspace_view_store = WorkspaceViewStore::new();
        let workspace_snapshot = BrowserSnapshot {
            wide: true,
            group_by: SessionGroupBy::Workspace,
            order_by: workspace_view_store.state().order_by,
            archived_filter: workspace_view_store.state().archived_filter,
            directory_flow_available: true,
            search_result_limit: api::SESSION_SEARCH_RESULT_LIMIT,
            ..BrowserSnapshot::default()
        };
        let workspace_browser = cx.new(|cx| WorkspaceBrowser::new(workspace_snapshot.clone(), cx));
        let mut right_controller = SidebarRightController::new("local-session");
        right_controller.hide();
        let initial_backend_revision = runtime.read(cx).backend_revision;
        let launch_backend_error = host_bridge.backend_error.clone();
        let runtime_subscription = cx.observe(&runtime, |this, runtime, cx| {
            let (projections, central_events, revision, state) =
                runtime.update(cx, |runtime, _| {
                    (
                        runtime.composer_projections,
                        runtime.take_central_events(),
                        runtime.backend_revision,
                        runtime.backend_state.clone(),
                    )
                });
            if let Some(events) = central_events {
                let trajectory_events = events.clone();
                if let Err(error) = this.central_engine.replace_window(events) {
                    eprintln!("dsh-gpui: conversation engine rejected window: {error}");
                }
                this.sync_trajectory_events(&trajectory_events, cx);
            }
            if revision != this.backend_revision {
                this.backend_revision = revision;
                this.apply_backend_state(state, cx);
            }
            this.context_meter
                .update(projections.context_pressure, projections.context_breakdown);
            cx.notify();
        });
        let right_sidebar = cx.new(|_| {
            let mut view = SidebarRightView::new(right_controller);
            view.render_body = Some(sidebar_right_body);
            view
        });
        let terminal_shutdown = cx.on_app_quit(|this, _| {
            let terminals = this.terminals.clone();
            for presentation in this.terminal_presentations.values_mut() {
                presentation.unmount();
            }
            async move {
                // Application shutdown releases terminal attachments and joins
                // close intents already saved by the user. Host terminals not
                // explicitly closed remain retained by the Host oracle.
                if let Some(terminals) = terminals {
                    terminals.dispose().await;
                }
            }
        });
        let workspace_events = cx.subscribe(&workspace_browser, |this, _, event, cx| {
            this.handle_workspace_browser_event(event.clone(), cx);
            cx.notify();
        });
        let overlay_copy = workspace_copy(
            cx.try_global::<Catalog>()
                .map_or(Locale::En, |catalog| catalog.locale()),
        );
        let session_rename_dialog = cx.new(|cx| SessionRenameView::new(overlay_copy, cx));
        let session_rename_events = cx.subscribe(&session_rename_dialog, |this, _, event, cx| {
            match event {
                SessionRenameEvent::RenameRequested { session_id, title } => {
                    this.confirm_session_rename(session_id, title, cx);
                }
                SessionRenameEvent::Settled => {
                    this.session_rename_dialog
                        .update(cx, |dialog, cx| dialog.settle(cx));
                }
            }
            cx.notify();
        });
        let workspace_dialogs = cx.new(|cx| WorkspaceDialogsView::new(overlay_copy, cx));
        let workspace_dialog_events = cx.subscribe(&workspace_dialogs, |this, _, event, cx| {
            match event {
                WorkspaceDialogEvent::RenameRequested {
                    workspace_id,
                    title,
                } => {
                    this.confirm_workspace_rename(workspace_id, title, cx);
                }
                WorkspaceDialogEvent::DeleteRequested { workspace_id } => {
                    this.confirm_workspace_delete(workspace_id, cx);
                }
                WorkspaceDialogEvent::Settled => {}
            }
            cx.notify();
        });
        let archive_confirm_dialog = cx.new(|cx| SessionArchiveConfirmView::new(overlay_copy, cx));
        let archive_confirm_events = cx.subscribe(&archive_confirm_dialog, |this, _, event, cx| {
            match event {
                ArchiveConfirmEvent::StopAndArchiveRequested { session_id } => {
                    this.stop_and_archive_session(session_id, cx);
                }
                ArchiveConfirmEvent::Settled => {
                    this.archive_confirm_dialog
                        .update(cx, |dialog, cx| dialog.settle(cx));
                }
            }
            cx.notify();
        });
        let workspace_toast = cx.new(|cx| WorkspaceToastView::new(overlay_copy, cx));
        let workspace_toast_events = cx.subscribe(&workspace_toast, |this, _, event, cx| {
            match event {
                WorkspaceToastEvent::Done => {
                    this.workspace_toast
                        .update(cx, |toast, cx| toast.dismiss(cx));
                }
                WorkspaceToastEvent::Action { action, session_id } => {
                    this.workspace_toast
                        .update(cx, |toast, cx| toast.dismiss(cx));
                    match action {
                        ToastActionId::UndoArchive => {
                            if let Some(session_id) = session_id {
                                this.unarchive_workspace_session(session_id, cx);
                            }
                        }
                        ToastActionId::ShowArchived => {
                            this.workspace_view_store
                                .set_archived_filter(ArchivedFilter::Show);
                            this.publish_workspace_snapshot(cx);
                        }
                        ToastActionId::OpenForkSource => {
                            if let Some(session_id) = session_id {
                                this.open_session_or_archived_notice(session_id, cx);
                            }
                        }
                    }
                }
            }
            cx.notify();
        });
        let registry = DefinitionRegistry::new();
        let central_effects = register_central_definitions(&registry)
            .expect("central workflow definitions register once");
        let central_engine = CentralConversationEngine::new(registry);

        let entity = cx.entity();
        let composer_attachment_view = cx.new(|cx| {
            AttachmentView::new(
                AttachmentPresentation::Composer,
                cx.global::<Catalog>().locale(),
                cx,
            )
        });
        let composer_attachment_view_events = cx.subscribe(
            &composer_attachment_view,
            |this, _, event, cx| match event {
                AttachmentEvent::Retry(id) => {
                    let id = id.clone();
                    this.retry_composer_upload(&id, cx);
                }
                AttachmentEvent::Remove(id) => {
                    let id = id.clone();
                    this.remove_composer_attachment(&id, cx);
                }
            },
        );
        let sidebar_entity = entity.clone();
        let sidebar_dispatch: sidebar_shell::Dispatch = Rc::new(move |action, window, cx| {
            let _ = sidebar_entity.update(cx, |this, cx| {
                this.handle_sidebar_action(action, window, cx)
            });
        });
        let stats_entity = entity.clone();
        let composer_stats_dispatch: StatsPillDispatch = Rc::new(move |gesture, _window, cx| {
            let _ = stats_entity.update(cx, |this, cx| {
                stats_pills::apply_stats_pill_gesture(&mut this.composer_stats_open, gesture);
                cx.notify();
            });
        });
        let meter_entity = entity.clone();
        let context_meter_dispatch: ContextMeterDispatch = Rc::new(move |gesture, _window, cx| {
            let _ = meter_entity.update(cx, |this, cx| {
                match gesture {
                    ContextMeterGesture::Toggle => this.context_meter.toggle(),
                    ContextMeterGesture::Close => this.context_meter.close(),
                }
                cx.notify();
            });
        });
        let hero_entity = entity.clone();
        let hero_dispatch: Rc<dyn Fn(HeroGesture, &mut Window, &mut App)> =
            Rc::new(move |gesture, window, cx| {
                let _ = hero_entity.update(cx, |this, cx| match gesture {
                    HeroGesture::ToggleWorkspaceMenu => this.toggle_workspace_picker(window, cx),
                });
            });
        let settings_entity = entity;
        let settings_dispatch: settings_shell::Dispatch = Rc::new(move |gesture, window, cx| {
            let _ = settings_entity.update(cx, |this, cx| {
                this.handle_settings_gesture(gesture, window, cx)
            });
        });
        let locale = cx.global::<Catalog>().locale();

        let agent_preset_remote = NativeAgentPresetsRemote::new(host_bridge.clone());
        let agent_preset_form = AgentPresetSnapshotStore::new(PresetFormSnapshot {
            status: ConfigFormStatus::Loading,
            writable: false,
            revision: None,
        });
        let agent_preset_revision_form = agent_preset_form.clone();
        let agent_preset_settings = NativeSettingsUpdateRemote::new(
            host_bridge.clone(),
            Rc::new(move |namespace, revision| {
                if namespace == AGENT_PRESET_SETTINGS_NS {
                    agent_preset_revision_form.update(|form| {
                        form.revision = Some(revision);
                    });
                }
            }),
        );
        let agent_preset_developer_tools = AgentPresetSnapshotStore::new(false);
        let agent_preset_copy =
            Rc::new(dsh_client_ui_agent_preset::units::u154b::AgentPresetCopy { locale });
        let agent_preset_section_controller = AgentPresetSectionController::new(
            agent_preset_remote.clone(),
            agent_preset_settings,
            Rc::new(agent_preset_form.clone()),
            agent_preset_copy,
        );
        let agent_preset_current_session = Rc::new(RefCell::new(None::<SeatSession>));
        let agent_preset_stage: SharedStage = Rc::new(RefCell::new(AgentPresetStage::default()));
        let agent_preset_seat_controller = AgentPresetSeatController::new(
            agent_preset_remote.clone(),
            {
                let current = agent_preset_current_session.clone();
                Rc::new(move || current.borrow().clone())
            },
            agent_preset_stage.clone(),
        );
        let agent_preset_roster_controller =
            AgentPresetSettingsController::new(agent_preset_remote.clone());
        let shell_for_creator = cx.entity();
        let start_creator_draft = {
            Rc::new(move |_: &mut Window, cx: &mut App| {
                let _ = shell_for_creator.update(cx, |this, cx| {
                    this.start_creator_session(cx);
                });
            }) as dsh_client_ui_agent_preset::units::u154a::Action
        };
        let agent_preset_seat_actions = {
            let load = {
                let controller = agent_preset_seat_controller.clone();
                Rc::new(move |_: &mut Window, cx: &mut App| {
                    let controller = controller.clone();
                    cx.spawn(async move |_| {
                        controller.load().await;
                    })
                    .detach();
                }) as dsh_client_ui_agent_preset::units::u154a::Action
            };
            let select = {
                let controller = agent_preset_seat_controller.clone();
                let analytics_bridge = host_bridge.clone();
                let coding_tools = agent_preset_developer_tools.clone();
                let current_session = agent_preset_current_session.clone();
                Rc::new(move |id: &str, _: &mut Window, cx: &mut App| {
                    let controller = controller.clone();
                    let analytics_bridge = analytics_bridge.clone();
                    let coding_tools = coding_tools.clone();
                    let current_session = current_session.clone();
                    let id = id.to_owned();
                    cx.spawn(async move |_| {
                        let bound = current_session.borrow().is_some();
                        let from = controller.store().snapshot().current.clone();
                        let outcome = controller.select(&id).await;
                        use dsh_client_ui_agent_preset::units::u154b::analytics::{
                            AnalyticsMode, analytics_mode,
                        };
                        let accepted = matches!(outcome, AgentPresetApplyOutcome::Applied)
                            || (matches!(outcome, AgentPresetApplyOutcome::Staged) && !bound);
                        let (Some(switch_from), Some(switch_to)) =
                            (analytics_mode(&from), analytics_mode(&id))
                        else {
                            return;
                        };
                        if !accepted
                            || switch_to == AnalyticsMode::Other
                            || switch_from == switch_to
                        {
                            return;
                        }
                        let event = json!({
                            "eventName": "agent_preset_switch",
                            "timestamp": chrono::Utc::now().timestamp_millis(),
                            "attributes": {
                                "switch_from": switch_from.as_str(),
                                "switch_to": switch_to.as_str(),
                                "code_work_view_enabled": *coding_tools.snapshot(),
                            },
                        });
                        let _ = analytics_bridge
                            .rpc_local_object("productAnalytics/report", json!({ "event": event }))
                            .await;
                    })
                    .detach();
                }) as dsh_client_ui_agent_preset::units::u154a::IdAction
            };
            let dismiss_refusal = {
                let controller = agent_preset_seat_controller.clone();
                Rc::new(
                    move |_: &dsh_client_ui_agent_preset::units::u154a::model::SeatError,
                          _: &mut Window,
                          _: &mut App| {
                        if let Some(error) = controller.store().snapshot().error.clone() {
                            controller.dismiss_refusal(&error);
                        }
                    },
                )
            };
            let introduced = {
                let controller = agent_preset_seat_controller.clone();
                Rc::new(move |_: &mut Window, _: &mut App| {
                    controller.introduced();
                }) as dsh_client_ui_agent_preset::units::u154a::Action
            };
            SeatActions {
                load,
                select,
                dismiss_refusal,
                introduced,
            }
        };
        let agent_preset_seat = cx.new(|cx| {
            AgentPresetSeatView::new(
                AgentPresetCopy::new(locale),
                agent_preset_seat_actions,
                window,
                cx,
            )
        });
        {
            let roster = agent_preset_roster_controller.clone();
            cx.spawn(async move |_, _| roster.load().await).detach();
        }
        let agent_preset_actions = {
            let controller = agent_preset_section_controller.clone();
            let load = {
                let controller = controller.clone();
                Rc::new(move |_: &mut Window, cx: &mut App| {
                    let controller = controller.clone();
                    cx.spawn(async move |_| {
                        controller.load().await;
                    })
                    .detach();
                }) as dsh_client_ui_agent_preset::units::u154a::Action
            };
            let view = {
                let controller = controller.clone();
                Rc::new(move |id: &str, _: &mut Window, cx: &mut App| {
                    let controller = controller.clone();
                    let id = id.to_owned();
                    cx.spawn(async move |_| {
                        controller.view(&id).await;
                    })
                    .detach();
                }) as dsh_client_ui_agent_preset::units::u154a::IdAction
            };
            let close_view = {
                let controller = controller.clone();
                Rc::new(move |_: &mut Window, _: &mut App| {
                    controller.close_view();
                }) as dsh_client_ui_agent_preset::units::u154a::Action
            };
            let make_default = {
                let controller = controller.clone();
                let seat = agent_preset_seat_controller.clone();
                let roster = agent_preset_roster_controller.clone();
                let form = agent_preset_form.clone();
                Rc::new(move |id: &str, _: &mut Window, cx: &mut App| {
                    let controller = controller.clone();
                    let seat = seat.clone();
                    let roster = roster.clone();
                    let form = form.clone();
                    let id = id.to_owned();
                    cx.spawn(async move |_| {
                        let sync = seat.blank_session_id().map(|expected| {
                            let seat = seat.clone();
                            Rc::new(move |selected: String| {
                                let seat = seat.clone();
                                let expected = expected.clone();
                                async move { seat.sync_blank_session(&expected, &selected).await }
                                    .boxed_local()
                            })
                                as dsh_client_ui_agent_preset::units::u154b::section_store::BlankSessionSync
                        });
                        let revision = form.snapshot().revision;
                        controller.make_default(&id, sync).await;
                        // The oracle's settings-document invalidation refreshes
                        // every roster surface after the write; this transport has
                        // no document event, so the committed revision is the signal.
                        if form.snapshot().revision != revision {
                            seat.load().await;
                            roster.load().await;
                        }
                    })
                    .detach();
                }) as dsh_client_ui_agent_preset::units::u154a::IdAction
            };
            let close_settings = {
                let dispatch = settings_dispatch.clone();
                Rc::new(move |window: &mut Window, cx: &mut App| {
                    dispatch(settings_shell::Gesture::Close, window, cx);
                }) as dsh_client_ui_agent_preset::units::u154a::Action
            };
            SectionActions {
                load,
                view,
                close_view,
                make_default,
                start_creator_draft: Some(start_creator_draft),
                close_settings,
            }
        };
        let agent_preset_section = cx.new(|cx| {
            AgentPresetSectionView::new(
                AgentPresetCopy::new(locale),
                agent_preset_actions,
                window,
                cx,
            )
        });
        let agent_preset_section_observation =
            dsh_client_ui_agent_preset::units::u154b::gpui_bind::observe_store(
                agent_preset_section_controller.store(),
                cx,
            );
        let agent_preset_seat_observation =
            dsh_client_ui_agent_preset::units::u154b::gpui_bind::observe_store(
                agent_preset_seat_controller.store(),
                cx,
            );
        let agent_preset_roster_observation =
            dsh_client_ui_agent_preset::units::u154b::gpui_bind::observe_store(
                &agent_preset_roster_controller.store,
                cx,
            );
        let account_ui = cx.new(|_| AccountUi::new(locale, false));
        let account_events = cx.subscribe(&account_ui, |this, _, command, cx| {
            this.handle_account_command(command.clone(), cx);
        });
        let notification_locale = Arc::new(std::sync::Mutex::new(locale.code().to_owned()));
        let notification_remote = Arc::new(NativeNotificationRemote {
            bridge: host_bridge.clone(),
            locale: notification_locale,
        });
        let notification_client = create_notification_client(
            notification_remote,
            locale.code(),
            Arc::new(|| ABSENT_POLL_INTERVAL_MS),
            runtime_handle.clone(),
        );
        let notice_events_sender = host_events.clone();
        let notice_store_subscription =
            notification_client.notices.subscribe(Arc::new(move || {
                let _ = notice_events_sender.send(HostEvent {
                    method: "account/notifications-updated",
                    result: Ok(Value::Null),
                });
            }));
        let notice_stack = cx.new(|_| {
            NoticeStack::new(
                account_notifications::Controller::new(locale.code().to_owned()),
                locale,
            )
        });
        let notice_events = cx.subscribe(&notice_stack, |this, _, interaction, cx| {
            notice_interaction(&this.notification_client.lifecycle, interaction);
            if interaction.event == account_notifications::Event::CtaClicked {
                this.settings_state.open();
                this.settings_state.select("account".to_owned());
                this.refresh_account_data(cx);
            }
            cx.notify();
        });
        let launcher_notices = notice_stack.clone();
        account_ui.update(cx, |ui, cx| {
            ui.set_notifications(
                Box::new(move |_| launcher_notices.clone().into_any_element()),
                cx,
            );
        });
        let models_store = ModelsSettingsStore::new(
            NativeModelsHost::new(host_bridge.clone()),
            NativeSettingsSchema::new(),
        );
        let settings_sections = SettingsSectionRegistry::new();
        let settings_section_registrations = register_product_settings_sections(&settings_sections);

        let models_section = cx.new(|cx| NativeModelsSection::new(host_bridge.clone(), window, cx));
        let browser_settings_report = activate_static_settings_manifest();
        let manual_workspace = WorkspaceBackend::current();
        let (workspace, workspace_error) = match &manual_workspace {
            Ok(workspace) => (Some(workspace.clone()), None),
            Err(error) => (None, Some(error.clone())),
        };
        let files_navigator =
            cx.new(|cx| FilesNavigatorView::new(FilesController::new(Vec::new()), cx));
        let document_preview = cx.new(|cx| DocumentPreview::new(locale, cx));
        let open_toast_source = OpenInAppToastSource::new(false);
        let open_toast = cx.new(|_| OpenInAppToast::new(open_toast_source.clone()));
        let open_path_cell = Rc::new(RefCell::new(None::<String>));
        let execute = {
            let handle = runtime_handle.clone();
            let open_path_cell = open_path_cell.clone();
            Rc::new(move |operation: OpenTargetOperation| {
                let path = open_path_cell.borrow().clone();
                let handle = handle.clone();
                Box::pin(async move {
                    let Some(path) = path else {
                        return OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError);
                    };
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    handle.spawn(async move {
                        let outcome = open_target_path(&path, operation).await;
                        let _ = tx.send(outcome);
                    });
                    rx.await
                        .unwrap_or(OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError))
                }) as futures::future::LocalBoxFuture<'static, OpenInAppOutcome>
            })
        };
        let report = {
            let source = open_toast_source.clone();
            Rc::new(move |outcome: OpenInAppOutcome| source.report(outcome))
        };
        let open_target = cx.new(|_| {
            OpenTargetButton::new(OpenTargetSpec {
                kind: OpenTargetKind::Directory,
                applications: Vec::new(),
                default_id: None,
                failed: false,
                busy: false,
                loading: true,
                prominent: false,
                shortcut_keys: None,
                execute: execute.clone(),
                report: report.clone(),
                refresh: None,
            })
        });
        let session_open_path_cell = Rc::new(RefCell::new(None::<String>));
        let session_execute = {
            let handle = runtime_handle.clone();
            let session_open_path_cell = session_open_path_cell.clone();
            Rc::new(move |operation: OpenTargetOperation| {
                let path = session_open_path_cell.borrow().clone();
                let handle = handle.clone();
                Box::pin(async move {
                    let Some(path) = path else {
                        return OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError);
                    };
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    handle.spawn(async move {
                        let outcome = open_target_path(&path, operation).await;
                        let _ = tx.send(outcome);
                    });
                    rx.await
                        .unwrap_or(OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError))
                }) as futures::future::LocalBoxFuture<'static, OpenInAppOutcome>
            })
        };
        let session_open_execute = session_execute.clone();
        let session_open_report = report.clone();
        let session_open_target = cx.new(|_| {
            OpenTargetButton::new(OpenTargetSpec {
                kind: OpenTargetKind::Directory,
                applications: Vec::new(),
                default_id: None,
                failed: false,
                busy: false,
                loading: true,
                prominent: false,
                shortcut_keys: None,
                execute: session_execute,
                report: report.clone(),
                refresh: None,
            })
        });
        let trajectory_table =
            cx.new(|cx| TrajectoryTable::new(native_trajectory_locale(locale), cx));
        let trajectory_table_events = cx.subscribe(&trajectory_table, |this, _, event, cx| {
            if matches!(event, TrajectoryTableEvent::InspectApplied) {
                this.pending_trajectory_inspect_call_id = None;
                cx.notify();
            }
        });
        let files_events = cx.observe(&files_navigator, |this, navigator, cx| {
            this.navigator_changed(navigator, cx);
        });
        let files_context_events = cx.subscribe(&files_navigator, |this, _, event, cx| {
            if let FilesNavigatorEvent::ContextMenu { path, kind, x, y } = event {
                this.file_context_menu = Some(FileContextMenuState {
                    path: path.clone(),
                    directory: *kind == FileEntryKind::Directory,
                    x: *x,
                    y: *y,
                });
                cx.notify();
            }
        });
        let document_events = cx.subscribe(&document_preview, |this, _, event, cx| {
            this.document_event(event, cx);
        });

        let language = locale.code();
        let sidebar_panels = vec![
            SidebarPanelMetadata {
                id: "plugins".into(),
                order: 0,
                label: plugin_copy(language, "panel", &[]),
                icon_glyph: "plugin-pinwheel-outline",
                trailing_badge: None,
            },
            SidebarPanelMetadata {
                id: "schedules".into(),
                order: 10,
                label: ScheduleCopy::manager(language).template("panel").to_owned(),
                icon_glyph: "clock-outline",
                trailing_badge: None,
            },
        ];
        let sidebar_panel_actions = vec![SidebarPanelActionsOccupant::EntryCustomization];
        let sidebar_open = f32::from(window.viewport_size().width) >= layout::SIDEBAR_AUTO_COLLAPSE;
        let mut sidebar_state = SidebarState::default();
        sidebar_state.collapsed = !sidebar_open;
        sidebar_state.width = layout::SIDEBAR_DEFAULT;
        sidebar_state.has_entry_actions = !sidebar_panel_actions.is_empty();
        let mut sidebar_more_focus = SidebarMoreFocus {
            anchor: cx.focus_handle(),
            browse: cx.focus_handle(),
            create: cx.focus_handle(),
            entries: HashMap::new(),
        };
        for panel in &sidebar_panels {
            if panel.id != sidebar_shell::FIXED_PANEL_ID {
                sidebar_more_focus.entries.insert(
                    panel.id.clone(),
                    EntryFocusHandles {
                        row: cx.focus_handle(),
                        pin: cx.focus_handle(),
                    },
                );
            }
        }
        let (shortcut_registry, shortcut_copy) =
            shortcuts::create_registry(locale, host_events.clone());
        let shortcut_persistence =
            shortcuts::create_persistence(Arc::clone(&shortcut_registry), host_events.clone());
        let registry_events = host_events.clone();
        let shortcut_registry_unsubscribe = shortcut_registry.subscribe(Box::new(move || {
            let _ = registry_events.send(HostEvent {
                method: "shortcuts/changed",
                result: Ok(Value::Null),
            });
        }));
        let shortcut_platform = shortcut_registry.platform;
        let describe = Rc::new(move |chord: &shortcut_ui::Chord| {
            shortcuts::describe_chord(chord, shortcut_platform)
        });
        let validate_registry = Arc::clone(&shortcut_registry);
        let validate = Rc::new(move |id: &str, chord: &shortcut_ui::Chord| {
            let (issue, mut conflicts) = shortcuts::validate_chord(&validate_registry, chord);
            conflicts.retain(|conflict| conflict != id);
            (issue, conflicts)
        });
        let recording_events = host_events.clone();
        let recording_hook: Rc<dyn Fn(bool)> = Rc::new(move |active| {
            let _ = recording_events.send(HostEvent {
                method: "shortcuts/recording",
                result: Ok(Value::Bool(active)),
            });
        });
        let shortcut_reference = cx.new(|cx| {
            let mut reference = ReferenceView::new(
                locale,
                shortcuts::ui_platform(shortcut_registry.platform),
                Rc::new(gpui_key_identity),
                describe,
                validate,
                cx,
            );
            reference.set_recording_hook(recording_hook);
            reference
        });
        let shortcut_write_events = cx.subscribe(&shortcut_reference, |this, _, event, cx| {
            this.handle_shortcut_write(event.write.clone(), cx);
        });
        {
            let persistence = Arc::clone(&shortcut_persistence);
            runtime_handle.spawn(async move {
                persistence.read_current().await;
            });
        }
        let shortcut_system = shortcuts::ShortcutSystem {
            registry: shortcut_registry,
            persistence: shortcut_persistence,
            copy: shortcut_copy,
        };
        let (terminal_roster_sender, terminal_roster_receiver) = mpsc::channel();
        let mut settings_onboarding_registry =
            settings_shell::SettingsOnboardingRegistry::default();
        settings_onboarding_registry.register("welcome-notice", -100);
        settings_onboarding_registry.register("deepseek-official", 0);
        let onboarding_use_api_key = Rc::new(RefCell::new(None));
        let plugin_manager_surface = cx.new(|cx| {
            plugin_manager::PluginManagerSurface::new(
                host_bridge.clone(),
                host_events.clone(),
                locale,
                f32::from(window.viewport_size().width),
                window,
                cx,
            )
        });
        let (remote_connection_clipboard_sender, remote_connection_clipboard_receiver) =
            mpsc::channel();
        let theme_runtime = ThemeRuntime::new(
            None,
            matches!(
                appearance_from_window(window.appearance()),
                Appearance::Dark
            ),
            None,
        );
        let appearance_row =
            cx.new(|cx| ThemeAppearanceRow::new(theme_runtime.clone(), locale.code(), cx));
        let font_settings_group =
            cx.new(|cx| FontSettingsGroup::new(theme_runtime.clone(), locale.code(), window, cx));
        let transcript_bridge = host_bridge.clone();
        let transcript_events = host_events.clone();
        let transcript_settings = cx.new(|_| {
            TranscriptViewRowView::new(Arc::new(move |selection, _, _| {
                let (key, value) = match selection {
                    TranscriptPreferenceSelection::Mode(mode) => ("transcriptView", mode.as_str()),
                    TranscriptPreferenceSelection::CollapseTiming(timing) => {
                        ("collapseTiming", timing.as_str())
                    }
                    TranscriptPreferenceSelection::FoldedReplies(replies) => {
                        ("foldedReplies", replies.as_str())
                    }
                };
                transcript_bridge.spawn_rpc(
                    "settings/mutate",
                    vec![
                        json!("ui-chat"),
                        json!([{ "op": "set", "path": [key], "value": value }]),
                    ],
                    transcript_events.clone(),
                );
            }))
        });
        let enter_bridge = host_bridge.clone();
        let enter_events = host_events.clone();
        let enter_behavior_row = cx.new(|cx| {
            EnterBehaviorRow::new(
                InputSubmitMode::Queue,
                move |behavior| {
                    let value = match behavior {
                        InputSubmitMode::Queue => "queue",
                        InputSubmitMode::Steer => "steer",
                    };
                    enter_bridge.spawn_rpc(
                        "settings/mutate",
                        vec![
                            json!("ui-conversation"),
                            json!([{ "op": "set", "path": ["busyEnter"], "value": value }]),
                        ],
                        enter_events.clone(),
                    );
                },
                cx,
            )
        });
        let appearance_events = cx.observe(&appearance_row, |this, _, cx| {
            this.theme_rows_changed(cx);
        });
        let font_events = cx.observe(&font_settings_group, |this, _, cx| {
            this.theme_rows_changed(cx);
        });
        let theme_snapshot = theme_runtime.snapshot();
        let default_text_family = cx.theme().typography.text_family.to_string();
        let default_code_family = cx.theme().typography.code_family.to_string();
        let permission_invalidation_pending = Arc::new(AtomicBool::new(false));
        let settings_invalidation_pending = Arc::new(AtomicBool::new(false));
        start_permission_event_listener(
            host_bridge.clone(),
            host_events.clone(),
            permission_invalidation_pending.clone(),
            settings_invalidation_pending.clone(),
        );
        let permission_picker = cx.new(|cx| {
            PermissionPicker::new(
                PermissionSurface::Settings {
                    configured: None,
                    revision: 0,
                    writable: false,
                },
                locale,
                cx,
            )
        });
        let permission_events = cx.subscribe(&permission_picker, |this, _, mutation, cx| {
            this.select_permission_preset(mutation.clone(), cx);
        });
        let permission_session_picker = cx.new(|cx| {
            PermissionPicker::new(
                PermissionSurface::Session {
                    current: String::new(),
                    locked: true,
                    compact: false,
                },
                locale,
                cx,
            )
        });
        let permission_session_events =
            cx.subscribe(&permission_session_picker, |this, _, mutation, cx| {
                this.select_session_permission_preset(mutation.clone(), cx);
            });

        let model_picker = cx.new(|cx| ModelPicker::new(locale, cx));
        let model_picker_events = cx.subscribe(&model_picker, |this, _, event, cx| match event {
            ModelPickerEvent::Open | ModelPickerEvent::RetryLoad => this.request_model_catalog(cx),
            ModelPickerEvent::Select(selection) => this.select_model(selection.clone(), cx),
        });

        let desktop_channel_path = launch::instance_directory().join("desktop/settings.json");
        let desktop_channel_bridge = Rc::new(DesktopChannelFileBridge::new(
            desktop_channel_path.clone(),
            settings_shell::DesktopUpdateChannel::Nightly,
        ));
        let channel_carrier: Rc<dyn DesktopChannelBridge> = desktop_channel_bridge.clone();
        let initial_channel = desktop_channel_bridge.state();
        let mut initial_update = DesktopUpdatePresentation::idle();
        initial_update.configuration_error = initial_channel.error;
        let update_open_bridge = desktop_channel_bridge.clone();
        let update_open_runtime = runtime_handle.clone();
        let update_open_action = Rc::new(move || {
            let bridge = update_open_bridge.clone();
            let path = desktop_channel_path.to_string_lossy().into_owned();
            let handle = update_open_runtime.clone();
            Box::pin(async move {
                // The packaged updater prompt is a separate coordinator seam. The
                // implemented carrier open action must still expose configuration
                // failures, so it reveals the durable settings document it reads.
                if bridge.state().error.is_none() {
                    return false;
                }
                let (tx, rx) = tokio::sync::oneshot::channel();
                handle.spawn(async move {
                    let outcome = open_target_path(&path, OpenTargetOperation::Reveal).await;
                    let _ = tx.send(matches!(outcome, OpenInAppOutcome::Revealed));
                });
                matches!(rx.await, Ok(true))
            }) as futures::future::LocalBoxFuture<'static, bool>
        });
        let desktop_update_bridge = Rc::new(ShellDesktopUpdateBridge::new(
            Some(channel_carrier),
            initial_update,
            update_open_action,
        ));
        let desktop_carrier_slots = Rc::new(RefCell::new(DesktopCarrierSlots::default()));
        let update_subscription = {
            let slots = desktop_carrier_slots.clone();
            desktop_update_bridge.subscribe(Box::new(move |presentation| {
                slots.borrow_mut().update = Some(presentation);
            }))
        };
        let channel_subscription = {
            let slots = desktop_carrier_slots.clone();
            desktop_channel_bridge.subscribe(Box::new(move |state| {
                slots.borrow_mut().channel = Some(state);
            }))
        };
        let mut terminal_sidebar = SidebarRightController::new("gpui-local");
        terminal_sidebar.hide();
        let stop_sequence_ms = Arc::new(AtomicU64::new(500));
        let stop_sequence_interval = Arc::clone(&stop_sequence_ms);
        let mut this = Self {
            agent_presets: None,
            sidebar_open,
            sidebar_state,
            sidebar_panels,
            sidebar_panel_actions,
            sidebar_more_focus,
            sidebar_dispatch,
            settings_state: SettingsShellState::default(),
            settings_document: SettingsDocumentState::default(),
            settings_desktop_update: DesktopUpdateView::default(),
            settings_desktop_channel: DesktopChannelSource::new(),
            desktop_channel_bridge,
            desktop_update_bridge,
            desktop_channel_menu_open: false,
            desktop_channel_notice_timer: None,
            desktop_update_source: DesktopUpdateSource::new(),
            desktop_carrier_subscriptions: DesktopCarrierSubscriptions {
                channel: Some(channel_subscription),
                update: Some(update_subscription),
            },
            settings_nav_scroll: ScrollHandle::new(),
            settings_options_scroll: ScrollHandle::new(),
            settings_dispatch,
            settings_onboarding_registry,
            onboarding_mount: None,
            onboarding_use_api_key,
            onboarding_api_key_requested: false,
            onboarding_write_active: None,
            onboarding_write_queue: std::collections::VecDeque::new(),
            onboarding_write_failed: None,
            settings_sections,
            _settings_section_registrations: settings_section_registrations,
            settings_panel_focus: SettingsPanelFocus::new(cx),
            settings_trigger_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            settings_previous_focus: None,
            settings_focus_pending: false,
            host_bridge,
            host_events,
            host_release_tracker: HostReleaseTracker::new(),
            settings_values: BTreeMap::new(),
            welcome_settings_revision: Arc::new(AtomicU64::new(u64::MAX)),
            settings_served: BTreeSet::new(),
            settings_loading: false,
            settings_describe_rerun: false,
            settings_describe_generation: 0,
            settings_writable: false,
            settings_error: launch_backend_error.clone(),
            language_menu_open: false,
            theme_runtime,
            appearance_row,
            font_settings_group,
            transcript_settings,
            enter_behavior_row,
            theme_snapshot,
            default_text_family,
            default_code_family,
            settings_descriptor_ready: false,
            permission_directory: PermissionDirectory::default(),
            permission_connection_generation: 1,
            permission_picker,
            permission_session_picker,
            model_picker,
            model_catalog: None,
            model_catalog_status: ModelDirectoryStatus::Idle,
            model_catalog_error: None,
            model_catalog_generation: 0,
            model_selection_generation: 0,
            model_selection_pending: None,
            permission_error: None,
            permission_descriptor_error: None,
            permission_refresh_after_pending: false,
            permission_invalidation_pending,
            settings_invalidation_pending,
            models_store,
            settings_account_section: None,
            _browser_settings_report: browser_settings_report,
            models_section,
            account_ui,
            account_watch: None,
            notification_client,
            notice_stack,
            _notice_store_subscription: notice_store_subscription,
            account_state: None,
            account_profile: None,
            account_balance: None,
            account_stream_failed: false,
            account_generation: 0,
            account_detail_generations: HashMap::new(),
            account_opened_attempt: None,
            account_returned_attempt: None,
            account_requests: HashMap::new(),
            agent_preset_section_controller,
            agent_preset_section,
            agent_preset_seat_controller,
            agent_preset_seat,
            agent_preset_roster_controller,
            agent_preset_stage,
            agent_preset_current_session,
            agent_preset_developer_tools,
            agent_preset_form,
            agent_preset_reconcile_requested: Rc::new(Cell::new(0)),
            agent_preset_reconcile_running: Rc::new(Cell::new(false)),
            _agent_preset_section_observation: agent_preset_section_observation,
            _agent_preset_seat_observation: agent_preset_seat_observation,
            _agent_preset_roster_observation: agent_preset_roster_observation,
            plugin_bundles: None,
            plugin_manager_surface,
            remote_connection_probe_started: false,
            remote_connection_available: false,
            remote_connection: None,
            remote_connection_pairing: Arc::new(std::sync::Mutex::new(None)),
            remote_connection_pairing_task: None,
            remote_connection_clipboard_sender,
            remote_connection_clipboard_receiver,
            _remote_connection_unsubscribers: Vec::new(),
            connection_indicator: if launch_backend_error.is_some() {
                Some(ConnectionIndicatorState::Disconnected)
            } else {
                Some(ConnectionIndicatorState::Connecting)
            },
            developer_tools: false,
            session_log_upload: false,
            action_cards_enabled: false,
            sidebar_width: layout::SIDEBAR_DEFAULT,
            sidebar_drag: None,
            right_split_drag: None,
            right_float_drag: None,
            right_tab_drag: None,
            right_strip_scrolls: HashMap::new(),
            last_viewport: f32::from(window.viewport_size().width),
            composer,
            composer_placeholder_mode: ComposerPlaceholderMode::Hero,
            composer_submitting: false,
            composer_submit_gate,
            composer_focus_key: None,
            composer_attachment_view,
            composer_attachment_projection_key: String::new(),
            _composer_attachment_view_events: composer_attachment_view_events,
            composer_controller: None,
            composer_attachment_ids: Vec::new(),
            composer_attachment_session: None,
            composer_uploads: DraftFileUploads::new(),
            composer_upload_rx,
            composer_upload_tx,
            _composer_upload_subscription: None,
            composer_upload_denied: false,
            remote_access_state: dsh_api_remote_access::units::u009a::ClientAccessState::new(Some(
                dsh_api_remote_access::units::u009a::RemoteAccessFrame::Baseline {
                    owner: true,
                    grants: None,
                },
            )),
            remote_access_ready: false,
            remote_access_started: false,
            remote_access_uplink: None,
            composer_claim: None,
            composer_stats_open: ComposerStatsOpen::default(),
            composer_stats_mode: PerformanceUsageMode::default(),
            composer_stats_dispatch,
            stop_sequence: stop_sequence::StopSequence::new(
                Arc::new(move || stop_sequence_interval.load(Ordering::Acquire)),
                Arc::new(|| {}),
            ),
            stop_sequence_ms,
            composer_attachments: Vec::new(),
            native_composer_attachment_session: None,
            command_catalog: BTreeMap::new(),
            command_catalog_loading: BTreeSet::new(),
            skill_catalog: BTreeMap::new(),
            skill_catalog_loading: BTreeSet::new(),
            command_menu_candidates: Rc::new(RefCell::new(Vec::new())),
            command_menu_highlight: 0,
            command_menu_dismissed: None,
            reference_menu: Rc::new(RefCell::new(None)),
            reference_menu_highlight: 0,
            reference_menu_dismissed: None,
            reference_menu_drilled: None,
            reference_menu_generation: 0,
            context_meter: ContextMeterState::default(),
            context_meter_dispatch,
            running_clock_active: Cell::new(false),
            workspace_browser,
            workspace_picker: None,
            workspace_picker_subscription: None,
            workspace_picker_open: false,
            pending_workspace_id: None,
            hero_dispatch,
            right_sidebar,
            workspace_snapshot,
            workspace_view_store,
            workspace_dirty: false,
            workspace_notice: None,
            workspace_notice_generation: 0,
            workspace_notice_timer: None,
            session_rename_dialog,
            workspace_dialogs,
            archive_confirm_dialog,
            workspace_toast,
            workspace_toast_seq: 0,
            workspace_search_request: 0,
            workspace_invalidation_key: 0,
            workspace_search_cancel: None,
            directory_picker: LocalDirectoryPicker::new(None),
            workspace_action_busy: false,
            toggle_focus: cx.focus_handle().tab_index(1).tab_stop(true),
            new_session_focus: cx.focus_handle().tab_index(2).tab_stop(true),
            terminal_focus: cx.focus_handle().tab_index(4).tab_stop(true),
            terminal_rename_focus: cx.focus_handle(),
            terminal_rename: None,
            terminal_sidebar,
            terminals: None,
            terminal_views: HashMap::new(),
            terminal_presentations: HashMap::new(),
            terminal_layouts: HashMap::new(),
            terminal_watches: HashMap::new(),
            terminal_roster_sender,
            terminal_roster_receiver,
            terminal_agent_controlled: HashMap::new(),
            terminal_shells: Vec::new(),
            terminal_shells_requested: false,
            terminal_shells_generation: 0,
            terminal_shell_cancellation: None,
            terminal_shell_menu_open: false,
            terminal_selected_shell: None,
            terminal_error: None,
            terminal_scrolls: HashMap::new(),
            terminal_pump_started: false,
            browser_store: Rc::new(RefCell::new(BrowserState::default())),
            browser_views: HashMap::new(),
            right_tab_menu: None,
            right_more_menu_open: false,
            right_unpinned_guide_entries: BTreeSet::new(),
            runtime,
            session_view: NativeSessionView::Chat,
            header_menu: None,
            session_panel_state: SessionPanelState::default(),
            trajectory_table,
            pending_trajectory_inspect_call_id: None,
            session_open_target,
            usage_open_turns: BTreeSet::new(),
            usage_toggle_suppressions: BTreeMap::new(),
            copied_turn: None,
            backend_revision: initial_backend_revision,
            transcript_list: ListState::new(0, ListAlignment::Bottom, px(600.0)),
            transcript_scrolled_up: false,
            transcript_limits: ResidencyLimits::default(),
            compaction_interactions: RefCell::new(BTreeMap::new()),
            compaction_cancellations: RefCell::new(BTreeMap::new()),
            system_prompt_open_rows: RefCell::new(BTreeSet::new()),
            process_open_rows: RefCell::new(VecDeque::new()),
            skill_rows: BTreeMap::new(),
            sidebar_scroll: ScrollHandle::new(),
            _central_effects: central_effects,
            central_engine,
            workflow_panels: HashMap::new(),
            session_id: SessionId("local".to_owned()),
            pending_navigations: Rc::new(RefCell::new(Vec::new())),
            session_panel_subagents: None,
            files_open: false,
            files_navigator,
            document_preview,
            open_target,
            session_open_path_cell,
            open_toast,
            open_toast_source,
            manual_workspace,
            workspace_watch: None,
            workspace_watch_generation: 0,
            file_workspace_key: Some(MANUAL_FILE_WORKSPACE_KEY.to_owned()),
            file_workspace_generation: 0,
            workspace,
            workspace_error,
            workspace_truncated: false,
            workspace_status: None,
            base_entries: Vec::new(),
            files_query: String::new(),
            files_search_excluded_paths: default_search_preferences()
                .rules
                .into_iter()
                .filter(|rule| rule.enabled)
                .map(|rule| rule.path)
                .collect(),
            files_search_include_hidden: default_search_preferences().show_hidden,
            files_search_respect_gitignore: default_search_preferences().respect_gitignore,
            loaded_dirs: BTreeSet::new(),
            scan_generation: 0,
            scan_in_flight: false,
            scan_pending: false,
            search_generation: 0,
            search_in_flight: false,
            pending_search: None,
            document_generation: 0,
            document_in_flight: false,
            document_poll_in_flight: false,
            pending_document_load: false,
            selected_file: None,
            preview_definitions: builtin_document_previews(),
            active_preview_id: None,
            preview_tab: TextTabState::default(),
            preview_zoom: ZoomPreference::default(),
            operation: None,
            operation_focus: cx.focus_handle().tab_index(5).tab_stop(true),
            file_context_menu: None,
            open_apps: Vec::new(),
            open_path_cell,
            open_execute: execute.clone(),
            open_report: report.clone(),
            session_open_execute,
            session_open_report,
            runtime_handle,
            shortcut_system,
            shortcut_reference,
            shortcut_projection: None,
            shortcut_settlements: Vec::new(),
            shortcut_open_requested: false,
            shortcut_recording_acknowledge: false,
            shortcut_recording_active: false,
            shortcut_held: BTreeSet::new(),
            _shortcut_registry_unsubscribe: shortcut_registry_unsubscribe,
            _subscriptions: vec![
                appearance,
                account_events,
                notice_events,
                composer_events,
                trajectory_table_events,
                workspace_events,
                session_rename_events,
                workspace_dialog_events,
                archive_confirm_events,
                workspace_toast_events,
                runtime_subscription,
                terminal_shutdown,
                files_events,
                files_context_events,
                document_events,
                appearance_events,
                font_events,
                shortcut_write_events,
                permission_events,
                permission_session_events,
                model_picker_events,
            ],
        };
        this.request_permission_catalog(cx);
        this.start_desktop_carrier_listener(desktop_carrier_slots, cx);
        let update_status_read = DesktopUpdateBridge::status(this.desktop_update_bridge.as_ref());
        cx.spawn(async move |entity, cx| {
            let presentation = update_status_read.await;
            let _ = entity.update(cx, |this, cx| {
                this.desktop_update_source.finish_status_read(presentation);
                this.settings_desktop_update = this.desktop_update_source.view().clone();
                cx.notify();
            });
        })
        .detach();
        let channel_read = DesktopChannelBridge::get(this.desktop_channel_bridge.as_ref());
        cx.spawn(async move |entity, cx| {
            let state = channel_read.await;
            let _ = entity.update(cx, |this, cx| {
                this.settings_desktop_channel.finish_initial_read(state);
                cx.notify();
            });
        })
        .detach();
        this.refresh_workspace(cx);
        this.load_open_apps(cx);
        this.sync_workspace_watch(cx);
        this.start_host_listener(host_rx, cx);
        this.start_running_clock(cx);
        this.start_account_stream(cx);
        this.host_bridge
            .spawn_events_stream(this.host_events.clone());
        let initial_backend_state = this.runtime.read(cx).backend_state.clone();
        this.apply_backend_state(initial_backend_state, cx);
        this
    }

    /// Backend readiness owns the first RPC. The oracle connection layer does
    /// not probe services before its endpoint exists; doing so produced a sticky
    /// transport failure and a permanent red disconnected indicator here.
    fn apply_backend_state(&mut self, state: Option<launch::BackendState>, cx: &mut Context<Self>) {
        match state {
            Some(launch::BackendState::Starting) => {
                if self.host_bridge.backend_error.is_none() {
                    self.connection_indicator = Some(ConnectionIndicatorState::Connecting);
                }
            }
            Some(launch::BackendState::Ready) => {
                self.connection_indicator = Some(ConnectionIndicatorState::Connecting);
                self.request_settings_describe(cx);
                self.refresh_account_data(cx);
            }
            Some(launch::BackendState::Error { message }) => {
                self.settings_loading = false;
                self.connection_indicator = Some(ConnectionIndicatorState::Disconnected);
                self.settings_error = Some(message.clone());
                self.settings_document.apply_describe(None, Some(message));
            }
            None => {
                if let Some(error) = self.host_bridge.backend_error.clone() {
                    self.settings_loading = false;
                    self.connection_indicator = Some(ConnectionIndicatorState::Disconnected);
                    self.settings_error = Some(error.clone());
                    self.settings_document.apply_describe(None, Some(error));
                }
            }
        }
    }

    fn start_running_clock(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |entity, cx| {
            loop {
                Timer::after(Duration::from_millis(
                    dsh_client_ui_chat::units::u126a::running::LIVE_RUN_CLOCK_INTERVAL_MS,
                ))
                .await;
                let _ = entity.update(cx, |this, cx| {
                    if this.runtime.read(cx).running_turn_start_ms.is_some() {
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn start_desktop_carrier_listener(
        &mut self,
        slots: Rc<RefCell<DesktopCarrierSlots>>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |entity, cx| {
            loop {
                if entity.update(cx, |_, _| ()).is_err() {
                    break;
                }
                let (channel, update) = {
                    let mut slots = slots.borrow_mut();
                    (slots.channel.take(), slots.update.take())
                };
                if channel.is_some() || update.is_some() {
                    let _ = entity.update(cx, |this, cx| {
                        if let Some(state) = channel {
                            this.settings_desktop_channel
                                .receive_subscription_state(state.clone());
                            this.desktop_update_bridge
                                .publish_channel_configuration(&state);
                        }
                        if let Some(presentation) = update {
                            this.desktop_update_source
                                .receive_presentation(presentation);
                            this.settings_desktop_update =
                                this.desktop_update_source.view().clone();
                        }
                        cx.notify();
                    });
                }
                Timer::after(Duration::from_millis(50)).await;
            }
        })
        .detach();
    }

    fn start_host_listener(&mut self, rx: mpsc::Receiver<HostEvent>, cx: &mut Context<Self>) {
        cx.spawn(async move |entity, cx| {
            loop {
                let mut events = Vec::new();
                while let Ok(event) = rx.try_recv() {
                    events.push(event);
                }
                let _ = entity.update(cx, |this, cx| {
                    this.drain_remote_connection_clipboard(cx);
                    if !events.is_empty() {
                        for event in events {
                            this.apply_host_event(event, cx);
                        }
                        cx.notify();
                    }
                });
                Timer::after(Duration::from_millis(50)).await;
            }
        })
        .detach();
    }

    fn request_settings_describe(&mut self, cx: &mut Context<Self>) {
        if self.settings_loading {
            self.settings_describe_rerun = true;
            return;
        }
        self.settings_loading = true;
        self.settings_describe_rerun = false;
        self.settings_describe_generation = self.settings_describe_generation.saturating_add(1);
        let generation = self.settings_describe_generation;
        let bridge = self.host_bridge.clone();
        cx.spawn(async move |entity, cx| {
            let result = bridge
                .rpc_local_object("settings/describe", json!({}))
                .await
                .map_err(|error| SettingsDescribeFailure {
                    transport: error.code == "transport/unavailable",
                    message: HarnessShell::bounded_text(&error.message, 4 * 1024),
                });
            let _ = entity.update(cx, |this, cx| {
                if generation == this.settings_describe_generation {
                    this.finish_settings_describe(result, cx);
                } else {
                    this.settings_loading = false;
                }
                if this.settings_describe_rerun {
                    this.request_settings_describe(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn finish_settings_describe(
        &mut self,
        result: Result<Value, SettingsDescribeFailure>,
        cx: &mut Context<Self>,
    ) {
        self.settings_loading = false;
        match result {
            Ok(value) => {
                self.connection_indicator = None;
                if Self::wire_json_allowed(&value) {
                    self.apply_settings_describe(&value, cx);
                } else {
                    let error = "settings/describe exceeded the shell memory budget".to_owned();
                    self.settings_error = Some(error.clone());
                    if !self.settings_descriptor_ready {
                        self.permission_descriptor_error = Some(error);
                    }
                }
            }
            Err(failure) => {
                // A business refusal from settings is panel state, not proof that the
                // otherwise Ready backend connection dropped. Only transport failures
                // own the global disconnected indicator.
                self.connection_indicator = failure
                    .transport
                    .then_some(ConnectionIndicatorState::Disconnected);
                self.settings_error = Some(failure.message.clone());
                if !self.settings_descriptor_ready {
                    self.permission_descriptor_error = Some(failure.message.clone());
                }
                self.settings_document
                    .apply_describe(None, Some(failure.message));
            }
        }
    }

    fn sync_welcome_settings_revision(&self) {
        let revision = self
            .settings_values
            .get("ui-settings-general")
            .and_then(|namespace| namespace.get("revision"))
            .and_then(Value::as_u64)
            .unwrap_or(u64::MAX);
        self.welcome_settings_revision
            .store(revision, Ordering::Release);
    }

    fn accept_settings_namespace(&mut self, value: Value, cx: &mut Context<Self>) {
        self.settings_describe_generation = self.settings_describe_generation.saturating_add(1);
        if self.settings_loading {
            self.settings_describe_rerun = true;
        }
        if !self.settings_descriptor_ready {
            return;
        }
        let Some(ns) = value.get("ns").and_then(Value::as_str).map(str::to_owned) else {
            return;
        };
        let Some((new_nodes, new_text)) = Self::wire_json_measure(&value) else {
            return;
        };
        if !self.settings_values.contains_key(&ns) && self.settings_values.len() >= 128 {
            return;
        }
        let mut retained_nodes = 0usize;
        let mut retained_text = 0usize;
        for (retained_ns, retained) in &self.settings_values {
            if retained_ns == &ns {
                continue;
            }
            let Some((nodes, text)) = Self::wire_json_measure(retained) else {
                return;
            };
            retained_nodes = retained_nodes.saturating_add(nodes);
            retained_text = retained_text.saturating_add(text);
        }
        if retained_nodes.saturating_add(new_nodes) > 20_000
            || retained_text.saturating_add(new_text) > 2 * 1024 * 1024
        {
            return;
        }
        self.settings_values.insert(ns.clone(), value.clone());
        self.sync_stop_sequence_interval();
        self.plugin_manager_surface.update(cx, |surface, cx| {
            surface.accept_settings_namespace(&value, cx);
        });
        self.sync_welcome_settings_revision();
        self.project_permission_picker(cx);
        if ns == "locale" {
            let preference = self
                .setting("locale", "preference")
                .and_then(Value::as_str)
                .map(str::to_owned);
            if let Some(preference) = preference
                && let Some(locale) = Locale::ALL
                    .iter()
                    .copied()
                    .find(|locale| locale.code() == preference)
            {
                cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(locale));
                self.adopt_locale_preference(cx);
            }
        }
        if ns == "ui-theme" {
            let theme_value = value.get("value").cloned().unwrap_or_else(|| json!({}));
            if let Ok(section) = serde_json::from_value::<ThemeSettings>(theme_value) {
                self.theme_runtime.adopt(section);
                let snapshot = self.theme_runtime.snapshot();
                self.theme_snapshot = snapshot.clone();
                self.apply_theme_snapshot(&snapshot, cx);
            }
        }
        if ns == "ui-conversation" {
            let behavior = self
                .setting("ui-conversation", "busyEnter")
                .and_then(Value::as_str)
                .and_then(|behavior| match behavior {
                    "steer" => Some(InputSubmitMode::Steer),
                    "queue" => Some(InputSubmitMode::Queue),
                    _ => None,
                });
            if let Some(behavior) = behavior {
                self.enter_behavior_row.update(cx, |row, cx| {
                    row.sync(behavior, cx);
                });
            }
        }
        self.sync_chat_preference_rows(cx);
    }

    fn spawn_permission_read(&mut self, read: permission_domain::Read, cx: &mut Context<Self>) {
        let bridge = self.host_bridge.clone();
        cx.spawn(async move |entity, cx| {
            let result = bridge
                .rpc_local_object("permissionPresets/catalog", json!({}))
                .await
                .map_err(|error| {
                    HarnessShell::bounded_text(
                        &format!("{}: {}", error.code, error.message),
                        4 * 1024,
                    )
                })
                .and_then(parse_permission_catalog);
            let _ = entity.update(cx, |this, cx| {
                if this.permission_directory.settle(read, result) {
                    if this.permission_directory.value().is_some() {
                        this.permission_error = None;
                    }
                    this.project_permission_picker(cx);
                    if this.permission_refresh_after_pending {
                        this.permission_refresh_after_pending = false;
                        this.refresh_permission_catalog(cx);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn request_permission_catalog(&mut self, cx: &mut Context<Self>) {
        self.permission_refresh_after_pending = false;
        if let Some(read) = self
            .permission_directory
            .connect(Some(self.permission_connection_generation))
        {
            self.spawn_permission_read(read, cx);
        }
    }

    fn refresh_permission_catalog(&mut self, cx: &mut Context<Self>) {
        if self.permission_directory.pending() {
            self.permission_refresh_after_pending = true;
            return;
        }
        if let Some(read) = self.permission_directory.changed() {
            self.spawn_permission_read(read, cx);
        }
    }

    fn project_permission_picker(&mut self, cx: &mut Context<Self>) {
        let configured = self
            .setting("permission", "defaultPreset")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let revision = self
            .settings_values
            .get("permission")
            .and_then(|namespace| namespace.get("revision"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let catalog = self.permission_directory.value().cloned().or_else(|| {
            self.permission_directory
                .failure()
                .map(|_| permission_domain::Catalog {
                    session_options: Vec::new(),
                    default_options: Vec::new(),
                    default_preset: String::new(),
                })
        });
        let locale = cx.global::<Catalog>().locale();
        let writable = self.settings_writable;
        self.permission_picker.update(cx, |picker, cx| {
            picker.project(
                catalog,
                PermissionSurface::Settings {
                    configured,
                    revision,
                    writable,
                },
                locale,
                cx,
            );
        });
    }

    /// Current-session permission projection (`permissions.currentValue` in
    /// the oracle). Absence means the capability is not composed and the
    /// composer seat stays empty.
    fn permission_session_current(&self, cx: &App) -> Option<String> {
        self.runtime
            .read(cx)
            .session
            .as_ref()?
            .projections
            .get("permissions")?
            .get("currentValue")
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    fn project_permission_session_picker(&mut self, locked: bool, cx: &mut Context<Self>) {
        let Some(current) = self.permission_session_current(cx) else {
            return;
        };
        let catalog = self.permission_directory.value().cloned();
        let locale = cx.global::<Catalog>().locale();
        self.permission_session_picker.update(cx, |picker, cx| {
            picker.project(
                catalog,
                PermissionSurface::Session {
                    current,
                    locked,
                    compact: false,
                },
                locale,
                cx,
            );
        });
    }

    /// Session picks use the oracle's existing `/permission <preset>` command
    /// writer rather than the settings mutation path used by the general
    /// settings row.
    fn model_current_selection(&self, cx: &App) -> Option<ModelSelection> {
        let projection = self
            .runtime
            .read(cx)
            .session
            .as_ref()?
            .projections
            .get("modelSelection")?;
        model_selection_projection_from_json(&projection)?.next
    }

    fn model_directory_state(&self, cx: &App) -> ModelDirectoryState {
        let current = self.model_current_selection(cx).or_else(|| {
            self.model_catalog
                .as_ref()
                .map(|catalog| catalog.default.clone())
        });
        let routable = match (&current, &self.model_catalog) {
            (Some(selection), Some(catalog)) => Some(catalog.groups.iter().any(|group| {
                group.id == selection.provider
                    && group.models.iter().any(|model| model.id == selection.model)
            })),
            (Some(_), None) => None,
            _ => Some(false),
        };
        ModelDirectoryState {
            current,
            retained_effort: None,
            routable,
            groups: self
                .model_catalog
                .as_ref()
                .map_or_else(Vec::new, |catalog| catalog.groups.clone()),
            failures: self
                .model_catalog
                .as_ref()
                .map_or_else(Vec::new, |catalog| catalog.failures.clone()),
            status: if self.model_selection_pending.is_some() {
                ModelDirectoryStatus::Selecting
            } else {
                self.model_catalog_status.clone()
            },
            pending: self.model_selection_pending.clone(),
            error: self.model_catalog_error.clone(),
        }
    }

    fn project_model_picker(&mut self, locked: bool, cx: &mut Context<Self>) {
        let state = self.model_directory_state(cx);
        let locale = cx.global::<Catalog>().locale();
        self.model_picker.update(cx, |picker, cx| {
            picker.project(state, locked, locale, cx);
        });
    }

    fn request_model_catalog(&mut self, cx: &mut Context<Self>) {
        if self.model_catalog_status == ModelDirectoryStatus::Loading {
            return;
        }
        self.model_catalog_generation = self.model_catalog_generation.saturating_add(1);
        let generation = self.model_catalog_generation;
        self.model_catalog_status = ModelDirectoryStatus::Loading;
        self.model_catalog_error = None;
        let bridge = self.host_bridge.clone();
        cx.spawn(async move |entity, cx| {
            let result = bridge
                .rpc_local_object("session/modelCatalog", json!({}))
                .await
                .map_err(|error| format!("{}: {}", error.code, error.message))
                .and_then(|value| {
                    serde_json::from_value::<ModelCatalog>(value)
                        .map_err(|error| format!("invalid model catalog: {error}"))
                });
            let _ = entity.update(cx, |this, cx| {
                if generation != this.model_catalog_generation {
                    return;
                }
                match result {
                    Ok(catalog) => {
                        this.model_catalog = Some(catalog);
                        this.model_catalog_status = ModelDirectoryStatus::Ready;
                        this.model_catalog_error = None;
                    }
                    Err(error) => {
                        this.model_catalog_status = ModelDirectoryStatus::Error;
                        this.model_catalog_error = Some(error);
                    }
                }
                this.project_model_picker(false, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn select_model(&mut self, selection: ModelSelection, cx: &mut Context<Self>) {
        let Some(session_id) = self.runtime.read(cx).active_session_id.clone() else {
            return;
        };
        self.model_selection_generation = self.model_selection_generation.saturating_add(1);
        let generation = self.model_selection_generation;
        self.model_selection_pending = Some(selection.clone());
        self.project_model_picker(false, cx);
        let bridge = self.host_bridge.clone();
        cx.spawn(async move |entity, cx| {
            let result = bridge
                .rpc_local_object(
                    "session/selectModel",
                    json!({
                        "sessionId": session_id.as_str(),
                        "provider": selection.provider,
                        "model": selection.model,
                        "reasoningEffort": selection.reasoning_effort,
                    }),
                )
                .await
                .map_err(|error| format!("{}: {}", error.code, error.message));
            let _ = entity.update(cx, |this, cx| {
                if generation != this.model_selection_generation {
                    return;
                }
                this.model_selection_pending = None;
                if let Err(error) = result {
                    this.model_catalog_error = Some(error);
                } else {
                    this.model_catalog_error = None;
                }
                this.project_model_picker(false, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn select_session_permission_preset(
        &mut self,
        mutation: PermissionMutation,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.runtime.read(cx).session.clone() else {
            self.permission_session_picker.update(cx, |picker, cx| {
                picker.settle(&mutation, cx);
            });
            return;
        };
        let picker_entity = self.permission_session_picker.clone();
        let runtime_entity = self.runtime.clone();
        cx.spawn(async move |_, cx| {
            let result = session
                .command(format!("/permission {}", mutation.preset))
                .await;
            let failure = match result {
                Ok(true) => None,
                Ok(false) => Some("the host offers no /permission command".to_owned()),
                Err(error) => Some(format!("{}: {}", error.code, error.message)),
            };
            let _ = picker_entity.update(cx, |picker, cx| {
                picker.settle(&mutation, cx);
            });
            if let Some(failure) = failure {
                let _ = runtime_entity.update(cx, |runtime, cx| {
                    runtime.error = Some(format!("permission switch failed: {failure}"));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn select_permission_preset(&mut self, mutation: PermissionMutation, cx: &mut Context<Self>) {
        if !self.settings_writable {
            self.permission_picker.update(cx, |picker, cx| {
                picker.settle(&mutation, cx);
            });
            return;
        }
        self.permission_error = None;
        let args = permission_mutation_args(&mutation);
        let bridge = self.host_bridge.clone();
        cx.spawn(async move |entity, cx| {
            let result = bridge.rpc_local_object("settings/mutate", args).await;
            let _ = entity.update(cx, |this, cx| {
                this.permission_picker.update(cx, |picker, cx| {
                    picker.settle(&mutation, cx);
                });
                match result {
                    Ok(value)
                        if value.get("ns").and_then(Value::as_str) == Some("permission")
                            && Self::wire_json_allowed(&value) =>
                    {
                        this.permission_error = None;
                        this.settings_error = None;
                        this.accept_settings_namespace(value, cx);
                    }
                    Ok(value) => {
                        this.permission_error = Some(if Self::wire_json_allowed(&value) {
                            "settings/mutate returned the wrong settings namespace".into()
                        } else {
                            "settings/mutate exceeded the shell memory budget".into()
                        });
                    }
                    Err(error) => {
                        this.permission_error =
                            Some(HarnessShell::bounded_text(&error.message, 4 * 1024));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn wire_json_within_budget(value: &Value, nodes: &mut usize, text: &mut usize) -> bool {
        const NODE_BUDGET: usize = 20_000;
        const TEXT_BUDGET: usize = 2 * 1024 * 1024;
        *nodes = nodes.saturating_add(1);
        if *nodes > NODE_BUDGET {
            return false;
        }
        match value {
            Value::String(value) => {
                *text = text.saturating_add(value.len());
                *text <= TEXT_BUDGET
            }
            Value::Array(values) => values
                .iter()
                .all(|value| Self::wire_json_within_budget(value, nodes, text)),
            Value::Object(object) => object.iter().all(|(key, value)| {
                *text = text.saturating_add(key.len());
                *text <= TEXT_BUDGET && Self::wire_json_within_budget(value, nodes, text)
            }),
            _ => true,
        }
    }

    fn wire_json_allowed(value: &Value) -> bool {
        Self::wire_json_within_budget(value, &mut 0, &mut 0)
    }

    fn open_compaction(&mut self, row_seq: u64, summary_seq: u64, cx: &mut Context<Self>) {
        let (client, sessions, session_id) = {
            let runtime = self.runtime.read(cx);
            match (
                runtime.session_client.clone(),
                runtime.sessions.clone(),
                runtime.active_session_id.clone(),
            ) {
                (Some(client), Some(sessions), Some(session_id)) => (client, sessions, session_id),
                _ => return,
            }
        };
        let identity = format!("{}:{row_seq}:{summary_seq}", session_id.as_str());
        let epoch = {
            let mut states = self.compaction_interactions.borrow_mut();
            let state = states
                .entry(row_seq)
                .or_insert_with(|| CompactionInteractionState::new(identity.clone()));
            let retired = state.reset_identity(identity);
            if let Some(retired) = retired {
                self.compaction_cancellations
                    .borrow_mut()
                    .remove(&(row_seq, retired))
                    .map(|cancellation| cancellation.cancel());
            }
            state.begin(true)
        };
        let Some(epoch) = epoch else {
            return;
        };
        let cancellation = CompactionCancellation::default();
        {
            let mut cancellations = self.compaction_cancellations.borrow_mut();
            cancellations.insert((row_seq, epoch), cancellation.clone());
            while cancellations.len() > 128 {
                let Some(oldest) = cancellations.keys().next().copied() else {
                    break;
                };
                if let Some(cancellation) = cancellations.remove(&oldest) {
                    cancellation.cancel();
                }
            }
        }
        let backend = NativeCompactionBackend {
            client,
            sessions,
            events: self.host_events.clone(),
        };
        let events = self.host_events.clone();
        let locale = cx.global::<Catalog>().locale();
        let session_id = session_id.to_string();
        self.host_bridge.runtime.spawn(async move {
            let failure =
                open_compaction_summary(&backend, &session_id, summary_seq, cancellation, locale)
                    .await;
            let _ = events.send(HostEvent {
                method: COMPACTION_SETTLED_EVENT,
                result: Ok(json!({
                    "rowSeq": row_seq,
                    "epoch": epoch,
                    "failure": failure,
                })),
            });
        });
        cx.notify();
    }

    fn wire_json_measure(value: &Value) -> Option<(usize, usize)> {
        let mut nodes = 0usize;
        let mut text = 0usize;
        Self::wire_json_within_budget(value, &mut nodes, &mut text).then_some((nodes, text))
    }

    fn apply_host_event(&mut self, event: HostEvent, cx: &mut Context<Self>) {
        if event.method == "$events" {
            if let Ok(value) = event.result {
                let name = value.get("event").and_then(Value::as_str).unwrap_or("");
                let args = value.get("args").cloned().unwrap_or(Value::Null);
                if name.starts_with("plugin-manager/") {
                    self.plugin_manager_surface.update(cx, |surface, cx| {
                        surface.host_event(name, &args, cx);
                    });
                } else if name == "web/providers-changed" {
                    self.plugin_manager_surface.update(cx, |surface, cx| {
                        surface.web_providers_changed(cx);
                    });
                } else if name == "credentials/reference-updated" {
                    let reference = args
                        .as_array()
                        .and_then(|args| args.first())
                        .and_then(Value::as_str)
                        .or_else(|| args.as_str())
                        .unwrap_or("")
                        .to_owned();
                    self.plugin_manager_surface.update(cx, |surface, cx| {
                        surface.web_credential_changed(&reference, cx);
                    });
                } else if matches!(name, "llm/adapters-updated" | "settings/document-updated") {
                    self.plugin_manager_surface.update(cx, |surface, cx| {
                        surface.subagent_catalog_changed(cx);
                    });
                }
            }
            return;
        }
        if event.method == "session/cancel-request" {
            if let Ok(value) = event.result {
                if let Some(generation) = value.get("generation").and_then(Value::as_u64) {
                    stop_trace(format!(
                        "host cancel request delivered generation={generation}"
                    ));
                    self.cancel_active_session(generation, cx);
                } else {
                    stop_trace("host cancel request missing generation");
                }
            } else {
                stop_trace("host cancel request carried an error result");
            }
            return;
        }
        match event.method {
            "remoteAccess/frame" => {
                match event.result {
                    Ok(value) => {
                        if let Ok(frame) = serde_json::from_value::<
                            dsh_api_remote_access::units::u009a::RemoteAccessFrame,
                        >(value)
                        {
                            if matches!(
                                frame,
                                dsh_api_remote_access::units::u009a::RemoteAccessFrame::Baseline { .. }
                            ) {
                                self.remote_access_ready = true;
                            }
                            self.remote_access_state.replace(frame);
                        }
                    }
                    Err(_) => {
                        self.remote_access_ready = false;
                        self.remote_access_state.unavailable();
                    }
                }
                self.refresh_composer_access();
                cx.notify();
            }
            "remoteAccess/closed" => {
                self.remote_access_ready = false;
                self.remote_access_state.unavailable();
                self.refresh_composer_access();
                cx.notify();
            }
            "composer-attachment/progress" => {
                if let Ok(value) = event.result {
                    let id = value.get("id").and_then(Value::as_str).unwrap_or("");
                    let loaded = value.get("loaded").and_then(Value::as_f64);
                    let total = value.get("total").and_then(Value::as_f64);
                    if let Some(attachment) = self
                        .composer_attachments
                        .iter_mut()
                        .find(|attachment| attachment.id == id)
                    {
                        attachment.progress = match (loaded, total) {
                            (Some(loaded), Some(total)) if total > 0.0 => {
                                Some((loaded / total).clamp(0.0, 1.0) as f32)
                            }
                            _ => None,
                        };
                    }
                    self.sync_composer_attachment_view(cx);
                }
            }
            "composer-attachment/settled" => {
                if let Ok(value) = event.result {
                    let id = value.get("id").and_then(Value::as_str).unwrap_or("");
                    if let Some(attachment) = self
                        .composer_attachments
                        .iter_mut()
                        .find(|attachment| attachment.id == id)
                    {
                        attachment.uploading = false;
                        attachment.progress = None;
                        if let Some(receipt) = value.get("receiptId").and_then(Value::as_str) {
                            attachment.receipt_id = Some(receipt.to_owned());
                            attachment.failure = None;
                        } else {
                            attachment.failure = value
                                .get("error")
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                                .or_else(|| Some("Upload failed".to_owned()));
                        }
                    }
                    self.sync_composer_attachment_view(cx);
                }
            }
            "settings/describe" => self.finish_settings_describe(
                event.result.map_err(|message| SettingsDescribeFailure {
                    message,
                    transport: false,
                }),
                cx,
            ),
            "settings/mutate" => match event.result {
                Ok(value) => {
                    self.settings_error = None;
                    let previous_performance_mode = self.performance_usage_mode();
                    if let Some(ns) = value.get("ns").and_then(Value::as_str).map(str::to_owned)
                        && Self::wire_json_allowed(&value)
                        && (self.settings_values.contains_key(&ns)
                            || self.settings_values.len() < 128)
                    {
                        self.settings_values.insert(ns.clone(), value.clone());
                        if ns == "locale" {
                            self.adopt_locale_preference(cx);
                        } else if ns == "ui-theme" {
                            let theme_value = self
                                .settings_values
                                .get("ui-theme")
                                .and_then(|namespace| namespace.get("value"))
                                .cloned()
                                .unwrap_or_else(|| json!({}));
                            if let Ok(section) =
                                serde_json::from_value::<ThemeSettings>(theme_value)
                            {
                                self.theme_runtime.adopt(section);
                                let snapshot = self.theme_runtime.snapshot();
                                self.theme_snapshot = snapshot.clone();
                                self.apply_theme_snapshot(&snapshot, cx);
                                self.appearance_row.update(cx, |row, cx| row.sync(cx));
                                self.font_settings_group.update(cx, |row, cx| row.sync(cx));
                            }
                        }
                    }
                    if previous_performance_mode != self.performance_usage_mode() {
                        apply_stats_pill_gesture(
                            &mut self.composer_stats_open,
                            dsh_client_ui_chat::units::u115a::stats_pills::StatsPillGesture::CloseAll,
                        );
                    }
                    self.accept_settings_namespace(value, cx);
                }
                Err(error) => {
                    self.settings_error = Some(error);
                    self.request_settings_describe(cx);
                }
            },
            "settings/update" => self.settle_onboarding_write(event.result, cx),
            "permissionPresets/events-ready" => {
                self.permission_connection_generation =
                    self.permission_connection_generation.saturating_add(1);
                self.request_permission_catalog(cx);
                self.request_settings_describe(cx);
            }
            "permission-presets/catalog-changed" => {
                self.permission_invalidation_pending
                    .store(false, Ordering::SeqCst);
                self.refresh_permission_catalog(cx);
            }
            "settings/document-updated" => {
                self.settings_invalidation_pending
                    .store(false, Ordering::SeqCst);
                self.request_settings_describe(cx);
            }
            "settings/openSettingsDocument" => {
                self.settings_document
                    .finish_open(event.result.err().map(Into::into));
            }
            "shell/hostBootProbe" => {
                if let Ok(value) = event.result {
                    let release = if value.is_null() {
                        None
                    } else {
                        value
                            .get("version")
                            .and_then(Value::as_str)
                            .map(|version| WebBootRelease {
                                version: version.to_owned(),
                                commit: value
                                    .get("commit")
                                    .and_then(Value::as_str)
                                    .map(str::to_owned),
                            })
                    };
                    self.host_release_tracker.observe(release);
                }
            }
            "account/getState"
            | "account/startSignIn"
            | "account/cancelSignIn"
            | "account/signOut" => {
                let result = event.result;
                if let Ok(value) = result.clone()
                    && let Ok(state) = remote::sanitize_account_view(&value)
                {
                    self.accept_account_state(state, false, cx);
                }
                if event.method != "account/getState" {
                    self.settle_account_request(event.method, result.map(|_| None), cx);
                }
            }
            "account/getProfile" => {
                if self.account_detail_generations.get(event.method)
                    == Some(&self.account_generation)
                {
                    self.account_profile = match event.result {
                        Ok(value) => Self::parse_account_profile(&value),
                        Err(_) => Some(AccountQuery::Failed),
                    };
                    self.refresh_account_ui(cx);
                }
            }
            "account/getBalance" => {
                if self.account_detail_generations.get(event.method)
                    == Some(&self.account_generation)
                {
                    self.account_balance = match event.result {
                        Ok(value) => Self::parse_account_balance(&value),
                        Err(_) => Some(AccountQuery::Failed),
                    };
                    self.refresh_account_ui(cx);
                }
            }
            "account/notifications-updated" => {
                self.sync_notice_stack(cx);
            }
            "account/hasRunningAccountTasks" => {
                let running = event
                    .result
                    .as_ref()
                    .ok()
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.settle_account_request(
                    event.method,
                    event.result.map(|_| {
                        Some(if running {
                            SignOutImpact::Running
                        } else {
                            SignOutImpact::Idle
                        })
                    }),
                    cx,
                );
            }
            "pluginManager/listBundles" => {
                if let Ok(value) = event.result {
                    self.plugin_bundles = Some(value);
                }
            }
            _ if event.method == COMPACTION_OPEN_EVENT => {
                if let Ok(value) = event.result
                    && let (Some(key), Some(markdown)) = (
                        value.get("key").and_then(Value::as_str),
                        value.get("markdown").and_then(Value::as_str),
                    )
                {
                    let key = key.to_owned();
                    let markdown = markdown.to_owned();
                    self.right_sidebar.update(cx, |view, cx| {
                        loop {
                            let compaction_tabs: Vec<(String, Option<String>)> = view
                                .controller
                                .layout
                                .primary
                                .tabs
                                .iter()
                                .filter(|tab| tab.id == "compaction-summary")
                                .map(|tab| (occurrence_key(tab), tab.content_key.clone()))
                                .collect();
                            if compaction_tabs.len() < MAX_COMPACTION_PREVIEW_TABS {
                                break;
                            }
                            let Some((oldest, _)) = compaction_tabs
                                .iter()
                                .find(|(_, content_key)| {
                                    content_key.as_deref() != Some(key.as_str())
                                })
                                .cloned()
                            else {
                                break;
                            };
                            close_tab(&mut view.controller.layout.primary, &oldest);
                        }
                        view.controller.open_content(
                            "compaction-summary",
                            Some(markdown),
                            Some(key),
                            Some(dsh_client_ui_chat::units::u115a::locale::t(
                                cx.global::<Catalog>().locale(),
                                "message.compaction",
                            )),
                        );
                        cx.notify();
                    });
                }
            }
            _ if event.method == COMPACTION_SETTLED_EVENT => {
                if let Ok(value) = event.result
                    && let (Some(row_seq), Some(epoch)) = (
                        value.get("rowSeq").and_then(Value::as_u64),
                        value.get("epoch").and_then(Value::as_u64),
                    )
                {
                    let failure = value
                        .get("failure")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    if let Some(state) = self.compaction_interactions.borrow_mut().get_mut(&row_seq)
                    {
                        state.finish(epoch, failure);
                    }
                    self.compaction_cancellations
                        .borrow_mut()
                        .remove(&(row_seq, epoch));
                }
            }
            "agentPresets/list" => {
                if let Ok(value) = event.result {
                    self.agent_presets = Some(value);
                }
            }
            "shortcuts/config" => {
                if let Ok(value) = event.result
                    && let Ok(snapshot) = serde_json::from_value(value)
                {
                    self.shortcut_system.registry.configure(snapshot);
                }
            }
            "shortcuts/open" => {
                self.shortcut_open_requested = true;
            }
            "settings/open-shortcut" => {
                self.settings_state.open();
                self.request_settings_describe(cx);
            }
            "settings/close-shortcut" => {
                self.settings_state.close();
            }
            "shortcuts/recording" => {
                if let Ok(value) = event.result
                    && let Some(active) = value.as_bool()
                {
                    cx.clear_key_bindings();
                    cx.bind_keys(shell_key_bindings(!active));
                    self.shortcut_recording_active = active;
                    self.shortcut_held.clear();
                    self.shortcut_recording_acknowledge |= active;
                }
            }
            "shortcuts/changed" => {}
            _ => {}
        }
    }

    fn apply_settings_describe(&mut self, value: &Value, cx: &mut Context<Self>) {
        let previous_performance_mode = self.performance_usage_mode();
        self.settings_error = None;
        self.permission_descriptor_error = None;
        self.settings_descriptor_ready = true;
        self.settings_writable = value
            .get("writable")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.settings_document
            .apply_describe(value.get("hasDocument").and_then(Value::as_bool), None);
        let mut namespaces_retained = BTreeMap::new();
        if let Some(namespaces) = value.get("namespaces").and_then(Value::as_array) {
            // The describe directory is the complete served-namespace list, so
            // the served set is replaced rather than accumulated: a namespace
            // that drops out of the directory ends its `whileServed` lifetime,
            // exactly as the oracle config-forms mirror disposes its rows.
            let mut served = BTreeSet::new();
            for namespace in namespaces.iter().take(128) {
                if let Some(ns) = namespace.get("ns").and_then(Value::as_str) {
                    namespaces_retained.insert(ns.to_owned(), namespace.clone());
                    served.insert(ns.to_owned());
                }
            }
            self.settings_served = served;
        }
        let plugin_manager_namespaces: Vec<Value> = namespaces_retained.values().cloned().collect();
        let plugin_manager_writable = self.settings_writable;
        self.settings_values = namespaces_retained;
        self.sync_stop_sequence_interval();
        self.plugin_manager_surface.update(cx, |surface, cx| {
            surface.apply_settings_directory(
                &plugin_manager_namespaces,
                plugin_manager_writable,
                cx,
            );
        });
        self.sync_welcome_settings_revision();
        self.project_permission_picker(cx);
        if let Some(preference) = self.setting("locale", "preference").and_then(Value::as_str) {
            if let Some(locale) = Locale::ALL
                .iter()
                .copied()
                .find(|locale| locale.code() == preference)
            {
                cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(locale));
                let lifecycle = self.notification_client.lifecycle.clone();
                cx.spawn(async move |_, _| locale_changed(&lifecycle, locale.code()).await)
                    .detach();
            }
        }
        if let Some(preference) = self
            .setting("ui-theme", "preference")
            .and_then(Value::as_str)
        {
            let preference = match preference {
                "light" => Some(dsh_ui_prelude::ThemePreference::Light),
                "dark" => Some(dsh_ui_prelude::ThemePreference::Dark),
                "system" => Some(dsh_ui_prelude::ThemePreference::System),
                _ => None,
            };
            if let Some(preference) = preference {
                cx.update_global::<Theme, _>(|theme, _| theme.set_preference(preference));
            }
        }
        self.adopt_locale_preference(cx);

        let theme_value = self
            .settings_values
            .get("ui-theme")
            .and_then(|namespace| namespace.get("value"))
            .cloned()
            .unwrap_or_else(|| json!({}));
        if let Ok(section) = serde_json::from_value::<ThemeSettings>(theme_value) {
            self.theme_runtime.adopt(section);
            let snapshot = self.theme_runtime.snapshot();
            self.theme_snapshot = snapshot.clone();
            self.apply_theme_snapshot(&snapshot, cx);
        }
        let writable = self.settings_writable;
        self.appearance_row.update(cx, |row, cx| {
            row.set_writable(writable, cx);
            row.sync(cx);
        });
        self.font_settings_group.update(cx, |row, cx| {
            row.set_writable(writable, cx);
            row.sync(cx);
        });
        let transcript_mode = TranscriptViewMode::parse_saved(
            self.setting("ui-chat", "transcriptView")
                .and_then(Value::as_str),
            TranscriptViewMode::Standard,
        );
        let collapse_timing = self
            .setting("ui-chat", "collapseTiming")
            .and_then(Value::as_str)
            .and_then(CollapseTiming::parse)
            .unwrap_or_default();
        let folded_replies = self
            .setting("ui-chat", "foldedReplies")
            .and_then(Value::as_str)
            .and_then(FoldedReplies::parse)
            .unwrap_or_default();
        self.transcript_settings.update(cx, |view, cx| {
            view.mode = transcript_mode;
            view.collapse_timing = collapse_timing;
            view.folded_replies = folded_replies;
            view.width = self.last_viewport;
            cx.notify();
        });
        if let Some(behavior) = self
            .setting("ui-conversation", "busyEnter")
            .and_then(Value::as_str)
        {
            let behavior = match behavior {
                "steer" => Some(InputSubmitMode::Steer),
                "queue" => Some(InputSubmitMode::Queue),
                _ => None,
            };
            if let Some(behavior) = behavior {
                self.enter_behavior_row.update(cx, |row, cx| {
                    row.sync(behavior, cx);
                });
            }
        }
        if let Some(enabled) = self
            .setting("ui-settings", "enabled")
            .and_then(Value::as_bool)
        {
            self.developer_tools = enabled;
            self.agent_preset_developer_tools.set(enabled);
            if !enabled {
                *self.agent_preset_stage.borrow_mut() = AgentPresetStage::default();
                let seat = self.agent_preset_seat_controller.clone();
                cx.spawn(async move |_, _| {
                    seat.apply().await;
                })
                .detach();
            }
            self.reconcile_agent_preset_coding_tools(cx);
        }
        if let Some(enabled) = self
            .setting("session-log-deepseek", "enabled")
            .and_then(Value::as_bool)
        {
            self.session_log_upload = enabled;
        }
        self.sync_account_onboarding(cx);
        if let Some(enabled) = self
            .setting("action-cards", "enabled")
            .and_then(Value::as_bool)
        {
            self.action_cards_enabled = enabled;
        }
        let revision = self
            .settings_values
            .get("agent-preset-registry")
            .and_then(|namespace| namespace.get("revision"))
            .and_then(Value::as_u64);
        self.agent_preset_form.set(PresetFormSnapshot {
            status: ConfigFormStatus::Ready,
            writable: self.settings_writable,
            revision,
        });
        self.reload_agent_preset_surfaces(cx);
        if previous_performance_mode != self.performance_usage_mode() {
            apply_stats_pill_gesture(
                &mut self.composer_stats_open,
                dsh_client_ui_chat::units::u115a::stats_pills::StatsPillGesture::CloseAll,
            );
        }
        self.sync_chat_preference_rows(cx);
    }

    fn setting(&self, ns: &str, key: &str) -> Option<&Value> {
        self.settings_values.get(ns)?.get("value")?.get(key)
    }

    fn sync_stop_sequence_interval(&self) {
        self.stop_sequence_ms.store(
            stop_sequence_interval_ms(self.setting("shortcuts", "stopSequenceMs")),
            Ordering::Release,
        );
    }

    fn close_stats_popover_on_escape(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        let stats_open = self.composer_stats_open != ComposerStatsOpen::default();
        let usage_open = !self.usage_open_turns.is_empty();
        if stats_open {
            self.composer_stats_open = ComposerStatsOpen::default();
        }
        if usage_open {
            self.usage_open_turns.clear();
        }
        self.usage_toggle_suppressions.clear();
        if stats_open || usage_open {
            cx.notify();
        }
    }

    fn performance_usage_mode(&self) -> PerformanceUsageMode {
        match self
            .setting("ui-chat", "performanceUsage")
            .and_then(Value::as_str)
        {
            Some("compact") => PerformanceUsageMode::Compact,
            _ => PerformanceUsageMode::Detailed,
        }
    }

    /// Mirror the Chat-owned General settings rows from the authoritative Host
    /// section. GPUI is the desktop composition, so an absent transcript-mode
    /// preference uses Standard rather than the Web client's Detailed default.
    fn sync_chat_preference_rows(&mut self, cx: &mut Context<Self>) {
        let mode = TranscriptViewMode::parse_saved(
            self.setting("ui-chat", "transcriptView")
                .and_then(Value::as_str),
            TranscriptViewMode::Standard,
        );
        let timing = self
            .setting("ui-chat", "collapseTiming")
            .and_then(Value::as_str)
            .and_then(CollapseTiming::parse)
            .unwrap_or_default();
        let replies = self
            .setting("ui-chat", "foldedReplies")
            .and_then(Value::as_str)
            .and_then(FoldedReplies::parse)
            .unwrap_or_default();
        let width = self.last_viewport;
        self.transcript_settings.update(cx, |row, cx| {
            row.mode = mode;
            row.collapse_timing = timing;
            row.folded_replies = replies;
            row.width = width;
            cx.notify();
        });
    }

    fn persist_setting(&mut self, ns: &'static str, key: &'static str, value: Value) {
        self.persist_settings_ops(
            ns,
            vec![json!({ "op": "set", "path": [key], "value": value })],
        );
    }

    fn persist_settings_ops(&mut self, ns: &'static str, ops: Vec<Value>) {
        if ops.is_empty() {
            return;
        }
        let revision = self
            .settings_values
            .get(ns)
            .and_then(|namespace| namespace.get("revision"))
            .and_then(Value::as_u64);
        let args = settings_mutate_args(ns, Value::Array(ops), revision);
        self.host_bridge
            .spawn_rpc_named("settings/mutate", args, self.host_events.clone());
    }

    fn start_account_stream(&mut self, cx: &mut Context<Self>) {
        if self.account_watch.is_some() {
            return;
        }
        let Some(backend) = self.host_bridge.backend.clone() else {
            return;
        };
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        self.account_watch = Some(remote::NativeAccountWatch::start(backend, tx));
        cx.spawn(async move |entity, cx| {
            while let Some(event) = rx.recv().await {
                if entity
                    .update(cx, |this, cx| this.apply_account_stream_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply_account_stream_event(
        &mut self,
        event: remote::NativeAccountStreamEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            remote::NativeAccountStreamEvent::Update {
                credentials_changed,
                state,
            } => {
                self.accept_account_state(state, credentials_changed, cx);
            }
            remote::NativeAccountStreamEvent::Failed => {
                self.account_stream_failed = true;
                notification_plugin_disposed(&self.notification_client.lifecycle);
                self.refresh_account_ui(cx);
            }
            remote::NativeAccountStreamEvent::Expired => {
                self.account_ui
                    .update(cx, |ui, cx| ui.notify_account(true, cx));
            }
        }
    }

    /// Apply one sanitized Host account frame. Every frame invalidates detail reads,
    /// exactly as the oracle publication does; signed-in frames then start one
    /// coalesced replacement read.
    fn accept_account_state(
        &mut self,
        state: Value,
        credentials_changed: bool,
        cx: &mut Context<Self>,
    ) {
        let previous_status = self
            .account_state
            .as_ref()
            .and_then(|state| state.get("status"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let previous_phase = self
            .account_state
            .as_ref()
            .and_then(|state| state.get("attempt"))
            .and_then(|attempt| attempt.get("phase"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let status = state
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        self.account_state = Some(state);
        self.account_stream_failed = false;
        self.account_generation = self.account_generation.wrapping_add(1);
        self.account_detail_generations.clear();
        self.account_profile = None;
        self.account_balance = None;
        let signed_in = account_notifications::notification_account_signed_in(&status, false);
        account_ui_changed(
            &self.notification_client.lifecycle,
            signed_in,
            credentials_changed || previous_status != status,
        );
        self.refresh_account_ui(cx);
        self.handle_account_state_side_effects(&previous_status, &previous_phase, cx);
        self.refresh_account_details(cx);
    }

    fn handle_account_state_side_effects(
        &mut self,
        _previous_status: &str,
        previous_phase: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = &self.account_state else {
            return;
        };
        let attempt = state.get("attempt").filter(|attempt| !attempt.is_null());
        if let Some(attempt) = attempt {
            let id = attempt
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let phase = attempt.get("phase").and_then(Value::as_str);
            if phase == Some("waiting-browser")
                && self.account_opened_attempt.as_deref() != Some(id)
                && let Some(url) = attempt.get("authorizeUrl").and_then(Value::as_str)
            {
                self.account_opened_attempt = Some(id.to_owned());
                if let Ok(url) = authorize_url_with_theme(url, cx.theme().appearance) {
                    cx.open_url(&url);
                }
            }
            if matches!(phase, Some("failed" | "expired"))
                && self.account_returned_attempt.as_deref() != Some(id)
            {
                self.account_returned_attempt = Some(id.to_owned());
                cx.activate(true);
            }
            if state.get("status").and_then(Value::as_str) == Some("credential-stored")
                && phase == Some("succeeded")
                && previous_phase != "succeeded"
            {
                self.host_bridge.spawn_rpc_named(
                    "session/initializeDefaultModel",
                    json!({}),
                    self.host_events.clone(),
                );
            }
        }
    }

    fn configured_family(normalized: &str, fallback: &str) -> String {
        let first = normalized
            .split(',')
            .next()
            .map(str::trim)
            .unwrap_or_default()
            .trim_matches('"')
            .trim_matches('\'');
        if first.is_empty() {
            fallback.to_owned()
        } else {
            first.to_owned()
        }
    }

    fn apply_theme_snapshot(&mut self, snapshot: &ThemeSnapshot, cx: &mut Context<Self>) {
        let text_family = Self::configured_family(
            snapshot.font_families.get(FontRole::Text),
            &self.default_text_family,
        );
        let code_family = Self::configured_family(
            snapshot.font_families.get(FontRole::Code),
            &self.default_code_family,
        );
        cx.update_global::<Theme, _>(|theme, _| {
            theme.set_preference(snapshot.preference);
            theme.typography.text_family = text_family.into();
            theme.typography.code_family = code_family.into();
            theme
                .typography
                .set_content_font_size(snapshot.font_sizes.get(FontRole::Text) as f32);
            theme.typography.code_font_size = snapshot.font_sizes.get(FontRole::Code) as f32;
        });
    }

    fn adopt_locale_preference(&self, cx: &mut Context<Self>) {
        let Some(preference) = self.setting("locale", "preference").and_then(Value::as_str) else {
            return;
        };
        if let Some(locale) = Locale::ALL
            .iter()
            .copied()
            .find(|locale| locale.code() == preference)
        {
            cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(locale));
            let code = locale.code();
            self.appearance_row
                .update(cx, |row, cx| row.set_locale(code, cx));
            self.font_settings_group
                .update(cx, |row, cx| row.set_locale(code, cx));
        }
    }

    fn select_locale(&mut self, locale: Locale, cx: &mut Context<Self>) {
        cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(locale));
        let code = locale.code();
        self.appearance_row
            .update(cx, |row, cx| row.set_locale(code, cx));
        self.font_settings_group
            .update(cx, |row, cx| row.set_locale(code, cx));
        self.persist_setting("locale", "preference", json!(locale.code()));
        self.language_menu_open = false;
        cx.notify();
    }

    fn persist_theme_delta(&mut self, previous: &ThemeSnapshot, next: &ThemeSnapshot) {
        let mut ops = Vec::new();
        if previous.preference != next.preference {
            ops.push(json!({
                "op": "set",
                "path": ["preference"],
                "value": next.preference.as_str(),
            }));
        }
        for role in FontRole::ALL {
            let size = next.font_sizes.get(role);
            if previous.font_sizes.get(role) != size {
                ops.push(json!({
                    "op": "set",
                    "path": [role.spec().field],
                    "value": size,
                }));
            }
            let family = next.font_families.get(role);
            if previous.font_families.get(role) != family {
                ops.push(json!({
                    "op": "set",
                    "path": [role.family_field()],
                    "value": family,
                }));
            }
        }
        self.persist_settings_ops("ui-theme", ops);
    }

    fn theme_rows_changed(&mut self, cx: &mut Context<Self>) {
        let next = self.theme_runtime.snapshot();
        if next != self.theme_snapshot {
            self.persist_theme_delta(&self.theme_snapshot.clone(), &next);
            self.theme_snapshot = next.clone();
            self.apply_theme_snapshot(&next, cx);
        }
        cx.notify();
    }

    fn account_client_metadata(&self, cx: &App) -> Value {
        let locale = cx.global::<Catalog>().locale().code();
        let offset = chrono::Local::now().offset().local_minus_utc();
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "locale": locale,
            "timezoneOffsetSeconds": offset,
        })
    }

    fn account_signed_in(&self) -> bool {
        self.account_state
            .as_ref()
            .and_then(|state| state.get("status"))
            .and_then(Value::as_str)
            == Some("credential-stored")
    }

    fn refresh_account_data(&mut self, cx: &App) {
        self.host_bridge
            .spawn_rpc_named("account/getState", json!({}), self.host_events.clone());
        self.refresh_account_details(cx);
    }

    fn refresh_account_details(&mut self, cx: &App) {
        if !self.account_signed_in() {
            return;
        }
        let client = self.account_client_metadata(cx);
        let generation = self.account_generation;
        self.account_detail_generations
            .insert("account/getProfile", generation);
        self.account_detail_generations
            .insert("account/getBalance", generation);
        self.host_bridge.spawn_rpc_named(
            "account/getProfile",
            json!({ "client": client }),
            self.host_events.clone(),
        );
        self.host_bridge.spawn_rpc_named(
            "account/getBalance",
            json!({ "client": client }),
            self.host_events.clone(),
        );
    }

    fn refresh_account_ui(&mut self, cx: &mut Context<Self>) {
        let signed_in = self
            .account_state
            .as_ref()
            .and_then(|state| state.get("status"))
            .and_then(Value::as_str)
            == Some("credential-stored");
        if signed_in && self.settings_account_section.is_none() {
            self.settings_account_section =
                Some(register_account_settings_section(&self.settings_sections));
        } else if !signed_in {
            self.settings_account_section = None;
        }
        let identity = self.account_state.as_ref().and_then(Self::account_identity);
        let profile = self.account_profile.clone();
        let balance = self.account_balance.clone();
        let stream_failed = self.account_stream_failed;
        self.account_ui.update(cx, |ui, cx| {
            ui.apply_remote_identity(identity, stream_failed, true, cx);
            if let Some(profile) = profile {
                ui.apply_profile(profile, cx);
            }
            if let Some(balance) = balance {
                ui.apply_balance(balance, cx);
            }
        });
    }

    fn sync_notice_stack(&mut self, cx: &mut Context<Self>) {
        let active = self.notification_client.lifecycle.active();
        let notices = self.notification_client.notices.snapshot();
        self.notice_stack.update(cx, |stack, cx| {
            stack.sync_account_notices(active, &notices, cx);
        });
    }

    fn account_identity(state: &Value) -> Option<AccountIdentityUi> {
        let links = state.get("links")?;
        let usage = links.get("usageUrl").and_then(Value::as_str)?.to_owned();
        let top_up = links.get("topUpUrl").and_then(Value::as_str)?.to_owned();
        let account_url = usage.strip_suffix("/usage").unwrap_or(&usage).to_owned();
        let signed_in = state.get("status").and_then(Value::as_str) == Some("credential-stored");
        let attempt = state.get("attempt").and_then(|attempt| {
            if attempt.is_null() {
                return None;
            }
            let phase = match attempt.get("phase").and_then(Value::as_str)? {
                "initializing" => AccountPhaseUi::Initializing,
                "waiting-browser" => AccountPhaseUi::WaitingBrowser,
                "exchanging" => AccountPhaseUi::Exchanging,
                "committing" => AccountPhaseUi::Committing,
                "succeeded" => AccountPhaseUi::Succeeded,
                "cancelled" => AccountPhaseUi::Cancelled,
                "expired" => AccountPhaseUi::Expired,
                _ => AccountPhaseUi::Failed,
            };
            Some(dsh_client_ui_settings_account::units::u152b::Attempt {
                id: SharedString::from(attempt.get("id").and_then(Value::as_str)?.to_owned()),
                authorize_url: attempt
                    .get("authorizeUrl")
                    .and_then(Value::as_str)
                    .map(|value| SharedString::from(value.to_owned())),
                phase,
                no_response: attempt.get("errorCode").and_then(Value::as_str)
                    == Some("no-response"),
            })
        });
        Some(AccountIdentityUi {
            signed_in,
            attempt,
            usage_url: usage.into(),
            top_up_url: top_up.into(),
            account_url: account_url.into(),
        })
    }

    fn bounded_text(text: &str, max: usize) -> String {
        if text.len() <= max {
            return text.to_owned();
        }
        let mut end = max.min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &text[..end])
    }

    fn account_detail_within_budget(value: &Value, nodes: &mut usize, text: &mut usize) -> bool {
        *nodes = nodes.saturating_add(1);
        if *nodes > 512 {
            return false;
        }
        match value {
            Value::String(value) => {
                *text = text.saturating_add(value.len());
                *text <= 65_536
            }
            Value::Array(values) => values
                .iter()
                .all(|value| Self::account_detail_within_budget(value, nodes, text)),
            Value::Object(object) => object.iter().all(|(key, value)| {
                *text = text.saturating_add(key.len());
                *text <= 65_536 && Self::account_detail_within_budget(value, nodes, text)
            }),
            _ => true,
        }
    }

    fn account_detail_allowed(value: &Value) -> bool {
        Self::account_detail_within_budget(value, &mut 0, &mut 0)
    }

    fn bounded_wire_string(value: Option<&Value>, limit: usize) -> Option<SharedString> {
        value
            .and_then(Value::as_str)
            .filter(|value| value.len() <= limit)
            .map(|value| SharedString::from(value.to_owned()))
    }

    fn parse_account_profile(value: &Value) -> Option<AccountQuery<AccountProfileUi>> {
        if value.is_null() {
            return None;
        }
        if !Self::account_detail_allowed(value) {
            return Some(AccountQuery::Failed);
        }
        Some(
            if value.get("status").and_then(Value::as_str) == Some("ready") {
                let profile = value.get("value").cloned().unwrap_or_else(|| json!({}));
                AccountQuery::Ready(AccountProfileUi {
                    id: Self::bounded_wire_string(profile.get("id"), 256),
                    avatar_url: Self::bounded_wire_string(profile.get("avatarUrl"), 4096),
                    name: Self::bounded_wire_string(profile.get("name"), 512),
                    contact: Self::bounded_wire_string(profile.get("contact"), 512),
                })
            } else {
                AccountQuery::Failed
            },
        )
    }

    fn parse_wallet(value: &Value) -> Option<AccountWalletUi> {
        let balance = value.get("balance").and_then(Value::as_str)?;
        let decimal = balance.len() <= 64
            && balance.bytes().any(|byte| byte.is_ascii_digit())
            && balance.bytes().all(|byte| {
                byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.' | b'e' | b'E')
            });
        if !decimal {
            return None;
        }
        Some(AccountWalletUi {
            balance: balance.to_owned(),
            cny: value.get("currency").and_then(Value::as_str) == Some("CNY"),
        })
    }

    fn parse_wallets(value: Option<&Value>) -> Option<Vec<AccountWalletUi>> {
        let rows = value?.as_array()?;
        if rows.len() > 32 {
            return None;
        }
        rows.iter().map(Self::parse_wallet).collect()
    }

    fn parse_account_balance(value: &Value) -> Option<AccountQuery<AccountBalanceUi>> {
        if value.is_null() {
            return None;
        }
        if !Self::account_detail_allowed(value) {
            return Some(AccountQuery::Failed);
        }
        Some(
            if value.get("status").and_then(Value::as_str) == Some("ready") {
                let Some(purchased) = Self::parse_wallets(value.get("value")) else {
                    return Some(AccountQuery::Failed);
                };
                let Some(granted) = Self::parse_wallets(value.get("bonusWallets")) else {
                    return Some(AccountQuery::Failed);
                };
                AccountQuery::Ready(AccountBalanceUi { purchased, granted })
            } else {
                AccountQuery::Failed
            },
        )
    }

    fn settle_account_request(
        &mut self,
        method: &'static str,
        result: Result<Option<SignOutImpact>, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(request) = self.account_requests.remove(method) else {
            return;
        };
        let result = result.map_err(|_| ());
        self.account_ui.update(cx, |ui, cx| {
            ui.settle(request, result, cx);
        });
    }

    fn spawn_account_write(&mut self, method: &'static str, request: u64, args: Value) {
        self.account_requests.insert(method, request);
        self.host_bridge
            .spawn_rpc_named(method, args, self.host_events.clone());
    }

    fn handle_account_command(&mut self, command: AccountCommand, cx: &mut Context<Self>) {
        match command {
            AccountCommand::RefreshAccount => {
                self.refresh_account_data(cx);
                let lifecycle = self.notification_client.lifecycle.clone();
                cx.spawn(async move |_, _| {
                    account_ui_refreshed(&lifecycle).await;
                })
                .detach();
            }
            AccountCommand::RefreshDetails => {
                self.refresh_account_details(cx);
            }
            AccountCommand::Start { request } => {
                self.account_requests.insert("account/startSignIn", request);
                let bridge = self.host_bridge.clone();
                let events = self.host_events.clone();
                let client = self.account_client_metadata(cx);
                self.host_bridge.runtime.spawn(async move {
                    let result = async {
                        let backend = bridge
                            .backend
                            .clone()
                            .ok_or_else(|| "desktop backend is unavailable".to_owned())?;
                        let origin = host_origin(&backend).await.map_err(|error| error.message)?;
                        host_rpc_named(
                            &backend,
                            "account/startSignIn",
                            json!({
                                "client": client,
                                "callbackOrigin": origin,
                                "loginSource": "desktop",
                            }),
                        )
                        .await
                    }
                    .await;
                    let _ = events.send(HostEvent {
                        method: "account/startSignIn",
                        result,
                    });
                });
            }
            AccountCommand::Cancel { request, attempt } => {
                self.spawn_account_write(
                    "account/cancelSignIn",
                    request,
                    json!({ "attemptId": attempt.as_str() }),
                );
            }
            AccountCommand::CheckRunning { request } => {
                self.spawn_account_write("account/hasRunningAccountTasks", request, json!({}));
            }
            AccountCommand::SignOut { request } => {
                self.spawn_account_write(
                    "account/signOut",
                    request,
                    json!({ "client": self.account_client_metadata(cx) }),
                );
            }
            AccountCommand::OpenSettings { account } => {
                self.begin_settings_open(cx);
                if account {
                    self.settings_state.select("account".to_owned());
                    self.refresh_account_data(cx);
                }
            }
            AccountCommand::OpenExternal(url) => {
                cx.open_url(&url);
            }
            AccountCommand::OpenAuthorization { url, .. } => {
                match authorize_url_with_theme(&url, cx.theme().appearance) {
                    Ok(url) => cx.open_url(&url),
                    Err(_) => cx.open_url(&url),
                }
            }
            AccountCommand::CopyAuthorization { attempt, url, .. } => {
                let copied_url = authorize_url_with_theme(&url, cx.theme().appearance)
                    .unwrap_or_else(|_| url.to_string());
                cx.write_to_clipboard(ClipboardItem::new_string(copied_url.clone()));
                self.account_ui.update(cx, |ui, cx| {
                    ui.clipboard_result(&attempt, &copied_url, true, cx);
                });
            }
            AccountCommand::UseApiKey { model_onboarding } => {
                if model_onboarding
                    && self
                        .onboarding_mount
                        .as_ref()
                        .is_some_and(|mount| mount.id() == "deepseek-official")
                {
                    self.onboarding_api_key_requested = true;
                } else {
                    self.settings_state.open();
                    self.settings_state.select("models".to_owned());
                }
            }
            AccountCommand::Contact => {
                let uid = match &self.account_profile {
                    Some(AccountQuery::Ready(profile)) => {
                        profile.id.as_deref().map(|value| value.to_string())
                    }
                    _ => None,
                };
                let device = format!(
                    "os={}; arch={}",
                    std::env::consts::OS,
                    std::env::consts::ARCH
                );
                if let Ok(url) = contact_url(
                    &ContactConfig::default(),
                    ContactContext {
                        uid: uid.as_deref(),
                        version: Some(env!("CARGO_PKG_VERSION")),
                        device_info: &device,
                        width: 0.,
                        height: 0.,
                        pixel_ratio: 1.,
                    },
                ) {
                    cx.open_url(&url);
                }
            }
            AccountCommand::SetLoginVisible(visible) => {
                self.account_ui.update(cx, |ui, cx| {
                    ui.set_login_visible(visible, cx);
                });
            }
            AccountCommand::Onboarding(change) => {
                use dsh_client_ui_settings_account::units::u152b as account_ui_model;
                if matches!(change, account_ui_model::OnboardingChange::Retry) {
                    self.retry_onboarding_write(cx);
                } else {
                    let preferences = match &change {
                        account_ui_model::OnboardingChange::Complete => {
                            Some(self.onboarding_completion_preferences("completed"))
                        }
                        account_ui_model::OnboardingChange::Skip => {
                            Some(self.onboarding_completion_preferences("skipped"))
                        }
                        _ => None,
                    };
                    let patch = match change {
                        account_ui_model::OnboardingChange::Step(step) => {
                            json!({"step": match step {
                                account_ui_model::Step::Welcome => "welcome",
                                account_ui_model::Step::Credit => "credit",
                                account_ui_model::Step::Purpose => "purpose",
                                account_ui_model::Step::Process => "process",
                                account_ui_model::Step::Done => "done",
                            }})
                        }
                        account_ui_model::OnboardingChange::Purpose(purpose) => {
                            json!({"purpose": purpose.map(|purpose| match purpose {
                                account_ui_model::Purpose::Office => "office",
                                account_ui_model::Purpose::Development => "development",
                                account_ui_model::Purpose::Both => "both",
                            })})
                        }
                        account_ui_model::OnboardingChange::Process(process) => {
                            json!({"process": match process {
                                account_ui_model::Process::Compact => "compact",
                                account_ui_model::Process::Standard => "standard",
                                account_ui_model::Process::Detailed => "detailed",
                            }})
                        }
                        account_ui_model::OnboardingChange::Complete => {
                            self.onboarding_completion_patch("completed")
                        }
                        account_ui_model::OnboardingChange::Skip => {
                            self.onboarding_completion_patch("skipped")
                        }
                        account_ui_model::OnboardingChange::Retry => unreachable!(),
                    };
                    self.enqueue_onboarding_write(OnboardingWrite { patch, preferences }, cx);
                }
            }
            AccountCommand::AvatarFailed { .. }
            | AccountCommand::SetModelOnboarding(_)
            | AccountCommand::OnboardingVisible(_)
            | AccountCommand::OnboardingWindowActive(_)
            | AccountCommand::OpenPlatform { .. }
            | AccountCommand::PlatformBounds { .. }
            | AccountCommand::ClosePlatform { .. }
            | AccountCommand::HoldQuota
            | AccountCommand::ReleaseQuota
            | AccountCommand::DismissQuota
            | AccountCommand::Track { .. } => {}
            AccountCommand::CompleteModelOnboarding => {
                self.persist_setting("ui-settings-account", "modelOnboarding", json!(false));
                if self
                    .onboarding_mount
                    .as_ref()
                    .is_some_and(|mount| mount.id() == "deepseek-official")
                {
                    self.complete_settings_onboarding("deepseek-official", cx);
                }
            }
        }
        cx.notify();
    }

    /// Project the durable onboarding progress, the write pipeline's state and
    /// the account sign-in fact into the presentation model, mirroring the
    /// oracle `onboarding-state.ts` derivation the persistence owner publishes.
    fn sync_account_onboarding(&mut self, cx: &mut Context<Self>) {
        use dsh_client_ui_settings_account::units::u152b as account_ui_model;
        let Some(progress) = self.settings_values.get("ui-settings-account").cloned() else {
            return;
        };
        let value = progress.get("value").cloned().unwrap_or_else(|| json!({}));
        let step = match value.get("step").and_then(Value::as_str) {
            Some("credit") => account_ui_model::Step::Credit,
            Some("purpose") => account_ui_model::Step::Purpose,
            Some("process") => account_ui_model::Step::Process,
            Some("done") => account_ui_model::Step::Done,
            _ => account_ui_model::Step::Welcome,
        };
        let purpose = match value.get("purpose").and_then(Value::as_str) {
            Some("office") => Some(account_ui_model::Purpose::Office),
            Some("development") => Some(account_ui_model::Purpose::Development),
            Some("both") => Some(account_ui_model::Purpose::Both),
            _ => None,
        };
        let process = match value.get("process").and_then(Value::as_str) {
            Some("standard") => Some(account_ui_model::Process::Standard),
            Some("detailed") => Some(account_ui_model::Process::Detailed),
            Some("compact") => Some(account_ui_model::Process::Compact),
            _ => None,
        };
        let signed_in = self
            .account_state
            .as_ref()
            .and_then(|state| state.get("status"))
            .and_then(Value::as_str)
            == Some("credential-stored");
        let settings_error = self.onboarding_write_failed.is_some();
        let status = if settings_error {
            account_ui_model::Status::Error
        } else if self.onboarding_write_active.is_some() {
            account_ui_model::Status::Saving
        } else {
            account_ui_model::Status::Ready
        };
        self.account_ui.update(cx, |ui, cx| {
            ui.set_onboarding(
                account_ui_model::Onboarding {
                    visible: signed_in && step != account_ui_model::Step::Done,
                    status,
                    settings_error,
                    step,
                    purpose,
                    process,
                    credit_funded: false,
                },
                cx,
            );
        });
    }

    /// Queue one onboarding persistence write behind any in-flight write, the
    /// oracle's serialized `updates` chain. Every write carries the complete
    /// next progress exactly like the oracle's `save`, so a retried or
    /// superseded write never loses the fields an earlier write edited. The
    /// base is the latest queued or in-flight write's intended progress, the
    /// oracle's draft chaining, falling back to the durable value or the fresh
    /// installation default. A fresh edit abandons the retry evidence of the
    /// write it supersedes.
    fn enqueue_onboarding_write(&mut self, mut write: OnboardingWrite, cx: &mut Context<Self>) {
        self.onboarding_write_failed = None;
        let base = self
            .onboarding_write_queue
            .back()
            .map(|queued| queued.patch.clone())
            .or_else(|| {
                self.onboarding_write_active
                    .as_ref()
                    .map(|active| active.patch.clone())
            })
            .unwrap_or_else(|| {
                self.setting("ui-settings-account", "version")
                    .map(|_| {
                        self.settings_values
                            .get("ui-settings-account")
                            .and_then(|row| row.get("value"))
                            .cloned()
                            .unwrap_or_else(|| json!({}))
                    })
                    .unwrap_or_else(|| {
                        json!({
                            "version": 1,
                            "step": "welcome",
                            "purpose": null,
                            "process": null,
                            "completion": null,
                            "usage": "compact",
                            "developerTools": false,
                        })
                    })
            });
        let mut merged = base.clone();
        if let (Some(edits), Some(base)) = (write.patch.as_object(), merged.as_object_mut()) {
            for (key, value) in edits {
                base.insert(key.clone(), value.clone());
            }
        } else {
            merged = write.patch.clone();
        }
        write.patch = merged;
        if self.onboarding_write_active.is_some() {
            self.onboarding_write_queue.push_back(write);
        } else {
            self.dispatch_onboarding_write(write, cx);
        }
        self.sync_account_onboarding(cx);
    }

    /// Retry the last refused write with its full preference pipeline, or the
    /// initial settings read when no write has failed, as the oracle's
    /// `retry()` does.
    fn retry_onboarding_write(&mut self, cx: &mut Context<Self>) {
        if self.onboarding_write_active.is_some() {
            return;
        }
        if let Some(write) = self.onboarding_write_failed.take() {
            self.dispatch_onboarding_write(write, cx);
        } else {
            self.request_settings_describe(cx);
        }
        self.sync_account_onboarding(cx);
    }

    /// Dispatch one write: active preferences first so a refused preference
    /// write can never leave a falsely completed installation, then the
    /// revision-checked progress patch. The revision is read at dispatch time
    /// so queued and retried writes never carry a stale expectation.
    fn dispatch_onboarding_write(&mut self, write: OnboardingWrite, cx: &mut Context<Self>) {
        if let Some((process, usage, developer_tools)) = &write.preferences {
            self.persist_settings_ops(
                "ui-chat",
                vec![
                    json!({"op": "set", "path": ["transcriptView"], "value": process}),
                    json!({"op": "set", "path": ["performanceUsage"], "value": usage}),
                ],
            );
            self.persist_setting("ui-settings", "enabled", json!(developer_tools));
        }
        let revision = self
            .settings_values
            .get("ui-settings-account")
            .and_then(|row| row.get("revision"))
            .and_then(Value::as_u64);
        let mut args = json!({ "ns": "ui-settings-account", "patch": write.patch.clone() });
        if let Some(revision) = revision {
            args["expectedRevision"] = json!(revision);
        }
        self.host_bridge
            .spawn_rpc_named("settings/update", args, self.host_events.clone());
        self.onboarding_write_active = Some(write);
        self.request_settings_describe(cx);
    }

    /// Settle the in-flight onboarding write. Success clears the retry
    /// evidence exactly like the oracle's `save` and folds the returned
    /// namespace view into the shell; refusal keeps the write for `retry()`.
    /// Either way the serialized chain advances to the next queued write.
    fn settle_onboarding_write(&mut self, result: Result<Value, String>, cx: &mut Context<Self>) {
        let write = self.onboarding_write_active.take();
        match result {
            Ok(value) => {
                self.onboarding_write_failed = None;
                if Self::wire_json_allowed(&value)
                    && value.get("ns").and_then(Value::as_str) == Some("ui-settings-account")
                {
                    self.accept_settings_namespace(value, cx);
                }
            }
            Err(error) => {
                self.settings_error = Some(error);
                if let Some(write) = write {
                    self.onboarding_write_failed = Some(write);
                }
                // The dispatch-time describe can settle before the write it
                // overlaps; reread so the shell never keeps a pre-write value.
                self.request_settings_describe(cx);
            }
        }
        if self.onboarding_write_active.is_none()
            && let Some(next) = self.onboarding_write_queue.pop_front()
        {
            self.dispatch_onboarding_write(next, cx);
        }
        self.sync_account_onboarding(cx);
    }

    fn onboarding_completion_preferences(&self, outcome: &str) -> (String, String, bool) {
        let purpose = self
            .setting("ui-settings-account", "purpose")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let current_process = self
            .setting("ui-settings-account", "process")
            .and_then(Value::as_str)
            .map(str::to_owned);
        derive_onboarding_completion(outcome, purpose.as_deref(), current_process.as_deref())
    }

    fn onboarding_completion_patch(&self, outcome: &str) -> Value {
        let (process, usage, developer_tools) = self.onboarding_completion_preferences(outcome);
        json!({
            "step": "done",
            "completion": outcome,
            "process": process,
            "usage": usage,
            "developerTools": developer_tools,
        })
    }

    fn credential_onboarding_automatic(&self) -> bool {
        self.setting("ui-settings-models", "credentialOnboarding")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    fn mount_settings_onboarding(
        &mut self,
        id: &str,
        explicit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<SettingsOnboardingMount> {
        match id {
            "welcome-notice" => {
                let controller = WelcomeNoticeStore::new(NativeWelcomeSettingsScope::new(
                    self.host_bridge.clone(),
                    self.host_events.clone(),
                ));
                let platform = Platform::current();
                let fullscreen = window.is_fullscreen();
                let shell = cx.weak_entity();
                let entity = cx.new(|cx| {
                    WelcomeNotice::new(
                        controller,
                        WelcomeOverlay {
                            frame_overlay_top: px(desktop_shell::views::frame_overlay_top(
                                platform, fullscreen,
                            )),
                            frame_chrome_top: px(desktop_shell::views::frame_chrome_top(
                                platform, fullscreen,
                            )),
                            reduce_motion: false,
                        },
                        move |_, cx| {
                            let _ = shell.update(cx, |this, cx| {
                                this.complete_settings_onboarding("welcome-notice", cx);
                            });
                        },
                        |error| {
                            eprintln!("dsh-gpui: preview notice acknowledgement failed: {error}")
                        },
                        window,
                        cx,
                    )
                });
                Some(SettingsOnboardingMount::Welcome { entity })
            }
            "deepseek-official" => {
                let host = Rc::new(NativeCredentialOnboardingHost {
                    bridge: self.host_bridge.clone(),
                    store: self.models_store.clone(),
                    account: self.account_ui.clone(),
                    use_api_key: self.onboarding_use_api_key.clone(),
                });
                let automatic = !explicit && self.credential_onboarding_automatic();
                let entity = cx
                    .new(|cx| DeepSeekOnboardingDialog::new(host, automatic, explicit, window, cx));
                let subscription = cx.subscribe(&entity, |this, _, _: &OnboardingComplete, cx| {
                    this.complete_settings_onboarding("deepseek-official", cx);
                });
                Some(SettingsOnboardingMount::DeepSeek {
                    entity,
                    _subscription: subscription,
                })
            }
            _ => None,
        }
    }

    fn complete_settings_onboarding(&mut self, id: &str, cx: &mut Context<Self>) {
        self.settings_state.complete_onboarding(id);
        if self
            .onboarding_mount
            .as_ref()
            .map(SettingsOnboardingMount::id)
            == Some(id)
        {
            self.onboarding_mount = None;
        }
        if id == "deepseek-official" {
            *self.onboarding_use_api_key.borrow_mut() = None;
            self.account_ui.update(cx, |ui, cx| {
                ui.set_model_onboarding(false, cx);
            });
        }
        cx.notify();
    }

    fn sync_account_model_onboarding(&mut self, active: bool, cx: &mut Context<Self>) {
        let current = self.account_ui.read(cx).signed_in();
        let _ = current;
        self.account_ui.update(cx, |ui, cx| {
            ui.set_model_onboarding(active, cx);
        });
    }

    fn deepseek_onboarding_snapshot(
        &self,
    ) -> (
        dsh_client_ui_settings_models::units::u155b::ModelsStatus,
        dsh_client_ui_settings_models::units::u155b::OnboardingReadiness,
        Option<OfficialCredentialTarget>,
    ) {
        use dsh_client_ui_settings_models::units::u155b::{
            ModelsStatus as StepStatus, OnboardingReadiness as StepReadiness,
        };
        let state = self.models_store.snapshot();
        let status = match state.status {
            ModelsStatus::Idle => StepStatus::Idle,
            ModelsStatus::Loading => StepStatus::Loading,
            ModelsStatus::Ready => StepStatus::Ready,
            ModelsStatus::Error => StepStatus::Error,
        };
        let readiness = match models_join::onboarding_readiness(&state) {
            models_join::OnboardingReadiness::Loading => StepReadiness::Loading,
            models_join::OnboardingReadiness::AdapterAbsent => StepReadiness::AdapterAbsent,
            models_join::OnboardingReadiness::ProviderReady => StepReadiness::ProviderReady,
            models_join::OnboardingReadiness::CredentialMissing => StepReadiness::CredentialMissing,
            models_join::OnboardingReadiness::Unavailable(reason) => match reason {
                models_join::OnboardingUnavailability::LoadFailed => StepReadiness::LoadFailed,
                models_join::OnboardingUnavailability::ProviderInactive => {
                    StepReadiness::ProviderInactive
                }
                models_join::OnboardingUnavailability::CredentialsUnavailable => {
                    StepReadiness::CredentialsUnavailable
                }
                models_join::OnboardingUnavailability::SettingsReadOnly => {
                    StepReadiness::SettingsReadOnly
                }
                models_join::OnboardingUnavailability::CredentialReadOnly => {
                    StepReadiness::CredentialReadOnly
                }
            },
        };
        let target = state
            .rows
            .iter()
            .find(|row| {
                let route = &row.entry.declaration;
                route.provider == "deepseek-official"
                    && route.settings_ns == "llm-deepseek"
                    && route.settings_path.is_empty()
            })
            .and_then(|row| {
                let namespace = state.namespaces.get("llm-deepseek")?;
                let credential = row.credential.as_ref().or(row.derived_credential.as_ref());
                let reference = row.api_key_env.clone().unwrap_or_else(|| {
                    models_join::derive_key_ref(&row.entry.declaration.provider)
                });
                Some(OfficialCredentialTarget {
                    reference,
                    auth_hints: row
                        .entry
                        .declaration
                        .native_auth
                        .as_ref()
                        .map(|auth| auth.env.clone())
                        .unwrap_or_default(),
                    saved: credential.and_then(|credential| {
                        credential.configured.then(|| {
                            (
                                credential.masked.clone().unwrap_or_default(),
                                credential.writable,
                            )
                        })
                    }),
                    schema_path_resolved: !namespace.schema.is_null(),
                    retry_failure: None,
                })
            });
        (status, readiness, target)
    }

    fn coordinate_settings_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sessions = self.runtime.read(cx).sessions.clone();
        let onboarding_active = sessions.as_ref().is_some_and(|sessions| {
            let list = sessions.list_snapshot();
            let main = list
                .by_id
                .values()
                .find(|summary| summary.retained_by.get("mainView").copied().unwrap_or(0) > 0);
            settings_shell::blank_hero_onboarding_active(
                list.phase == api::SessionListPhase::Ready,
                main.map(|summary| summary.blank),
            )
        });
        let steps = self.settings_onboarding_registry.steps();
        let step = self
            .settings_state
            .coordinate_onboarding(&steps, onboarding_active)
            .map(|step| {
                (
                    step.id.clone(),
                    self.settings_state.requested_onboarding.is_some(),
                )
            });
        if self.onboarding_api_key_requested {
            self.onboarding_api_key_requested = false;
            let callback = self.onboarding_use_api_key.borrow().clone();
            if let Some(callback) = callback {
                callback(window, cx);
            }
        }
        match (
            step,
            self.onboarding_mount
                .as_ref()
                .map(SettingsOnboardingMount::id),
        ) {
            (Some((id, _explicit)), Some(mounted)) if mounted == id => {
                let deepseek_entity = match self.onboarding_mount.as_ref() {
                    Some(SettingsOnboardingMount::DeepSeek { entity, .. }) => Some(entity.clone()),
                    _ => None,
                };
                if let Some(entity) = deepseek_entity {
                    let (status, readiness, target) = self.deepseek_onboarding_snapshot();
                    entity.update(cx, |dialog, cx| {
                        dialog.update_snapshot(status, readiness, target, window, cx);
                    });
                }
            }
            (Some((id, explicit)), _) => {
                self.onboarding_mount = self.mount_settings_onboarding(&id, explicit, window, cx);
                if id == "deepseek-official" && self.onboarding_mount.is_some() {
                    self.sync_account_model_onboarding(true, cx);
                }
            }
            (None, _) => {
                if self
                    .onboarding_mount
                    .as_ref()
                    .is_some_and(|mount| mount.id() == "deepseek-official")
                {
                    self.sync_account_model_onboarding(false, cx);
                }
                self.onboarding_mount = None;
                *self.onboarding_use_api_key.borrow_mut() = None;
            }
        }
    }

    fn ensure_models_loaded(&mut self, cx: &mut Context<Self>) {
        if self.models_store.snapshot().status != ModelsStatus::Idle {
            return;
        }
        let load = self.models_store.load();
        cx.spawn(async move |this, cx| {
            load.refresh.await;
            let _ = load.completion.await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn request_section_data(&mut self, section: &str, cx: &mut Context<Self>) {
        match section {
            "account" => self.refresh_account_data(cx),
            "models" => self.ensure_models_loaded(cx),
            "agent-presets" if self.agent_presets.is_none() => self.host_bridge.spawn_rpc_named(
                "agentPresets/list",
                json!({}),
                self.host_events.clone(),
            ),
            "plugins" if self.plugin_bundles.is_none() => self.host_bridge.spawn_rpc_named(
                "pluginManager/listBundles",
                json!({}),
                self.host_events.clone(),
            ),
            _ => {}
        }
    }

    fn track_product_event(&self, event_name: &'static str, attributes: Value) {
        let Some(backend) = self.host_bridge.backend.clone() else {
            return;
        };
        let event = json!({
            "eventName": event_name,
            "timestamp": chrono::Utc::now().timestamp_millis(),
            "attributes": attributes,
        });
        self.host_bridge.runtime.spawn(async move {
            // Product analytics is deliberately fire-and-forget: transport failure
            // must never interrupt or backfill behind the user action.
            let _ = host_rpc_named(
                &backend,
                "productAnalytics/report",
                json!({ "event": event }),
            )
            .await;
        });
    }

    fn track_sidebar_menu_click(&self, menu_name: &str, position: &'static str) {
        self.track_product_event(
            "sidebar_menu_click",
            json!({ "menu_name": menu_name, "position": position }),
        );
    }

    fn track_more_menu_item_click(&self, action: &'static str) {
        self.track_product_event(
            "more_menu_item_click",
            json!({ "region": "sidebar", "action": action }),
        );
    }

    fn first_sidebar_menu_focus(&self) -> FocusHandle {
        if let Some(panel) = self
            .sidebar_state
            .unpinned_panels(&self.sidebar_panels)
            .first()
            && let Some(handles) = self.sidebar_more_focus.entries.get(&panel.id)
        {
            return handles.row.clone();
        }
        if self
            .sidebar_panels
            .iter()
            .any(|panel| panel.id == sidebar_shell::FIXED_PANEL_ID)
        {
            self.sidebar_more_focus.browse.clone()
        } else {
            self.sidebar_more_focus.create.clone()
        }
    }

    fn handle_sidebar_action(
        &mut self,
        action: SidebarAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            SidebarAction::ToggleSidebar => {
                self.sidebar_open = !self.sidebar_open;
                self.sidebar_state.toggle_collapsed();
            }
            SidebarAction::StartSession(_) => self.reset_session(cx),
            SidebarAction::SelectPanel(id) => {
                if let Some(entry) = official_entry(&id) {
                    self.track_sidebar_menu_click(entry.as_str(), "sidebar");
                }
                self.sidebar_state.select_panel(id.clone());
            }
            SidebarAction::SelectPanelMore(id) => {
                if let Some(entry) = official_entry(&id) {
                    self.track_sidebar_menu_click(entry.as_str(), "sidebar_more");
                }
                if self.sidebar_panels.iter().any(|panel| panel.id == id) {
                    self.sidebar_state.select_panel(id);
                }
            }
            SidebarAction::SetPinned { id, pinned } => {
                self.sidebar_state.pins.set_pinned(&id, pinned);
            }
            SidebarAction::ToggleMoreMenu => {
                self.track_sidebar_menu_click("more", "sidebar");
                self.sidebar_state.more_open = !self.sidebar_state.more_open;
                if self.sidebar_state.more_open {
                    let focus = self.first_sidebar_menu_focus();
                    window.focus(&focus);
                }
            }
            SidebarAction::DismissMoreMenu => {
                self.sidebar_state.more_open = false;
            }
            SidebarAction::BrowsePlugins => {
                self.track_more_menu_item_click("browse_plugins");
                self.sidebar_state
                    .select_panel(sidebar_shell::FIXED_PANEL_ID);
            }
            SidebarAction::CreatePlugin => {
                self.track_more_menu_item_click("create_plugin");
                self.start_creator_draft(cx);
            }
            _ => {}
        }
        cx.notify();
    }

    fn agent_preset_view_state(
        state: &dsh_client_ui_agent_preset::units::u154b::AgentPresetSectionState,
    ) -> dsh_client_ui_agent_preset::units::u154a::model::AgentPresetSectionState {
        use dsh_client_ui_agent_preset::units::u154a::model as view_model;
        use dsh_client_ui_agent_preset::units::u154b::section_store::SectionStatus;
        view_model::AgentPresetSectionState {
            status: match state.status {
                SectionStatus::Idle => view_model::RosterStatus::Idle,
                SectionStatus::Loading => view_model::RosterStatus::Loading,
                SectionStatus::Ready => view_model::RosterStatus::Ready,
                SectionStatus::Error => view_model::RosterStatus::Error,
            },
            error: state.error.clone(),
            saving: state.saving,
            rows: state
                .rows
                .iter()
                .map(|row| view_model::AgentPresetRow {
                    id: row.id.clone(),
                    is_default: row.is_default,
                    name: row.name.clone(),
                    description: row.description.clone(),
                    broken: row.broken.clone(),
                })
                .collect(),
            view: state.view.as_ref().map(|view| view_model::PresetView {
                id: view.id.clone(),
                title: view.title.clone(),
                content: view.content.clone(),
            }),
        }
    }

    fn agent_preset_roster_view_state(
        state: &dsh_client_ui_agent_preset::units::u154b::AgentPresetSettingsState,
    ) -> dsh_client_ui_agent_preset::units::u154a::model::AgentPresetSettingsState {
        use dsh_client_ui_agent_preset::units::u154a::model as view_model;
        use dsh_client_ui_agent_preset::units::u154b::settings_store::RosterStatus;
        view_model::AgentPresetSettingsState {
            status: match state.status {
                RosterStatus::Idle => view_model::RosterStatus::Idle,
                RosterStatus::Loading => view_model::RosterStatus::Loading,
                RosterStatus::Ready => view_model::RosterStatus::Ready,
                RosterStatus::Error => view_model::RosterStatus::Error,
                RosterStatus::Unavailable => view_model::RosterStatus::Unavailable,
            },
            options: state
                .options
                .iter()
                .map(|option| view_model::AgentPresetOption {
                    id: option.id.clone(),
                    name: option.name.clone(),
                    description: option.description.clone(),
                })
                .collect(),
            error: state.error.clone(),
        }
    }

    fn agent_preset_seat_view_state(
        state: &dsh_client_ui_agent_preset::units::u154b::AgentPresetSeatState,
    ) -> dsh_client_ui_agent_preset::units::u154a::model::AgentPresetSeatState {
        use dsh_client_ui_agent_preset::units::u154a::model as view_model;
        use dsh_client_ui_agent_preset::units::u154b::seat_store::SeatError;
        view_model::AgentPresetSeatState {
            options: state
                .options
                .iter()
                .map(|option| view_model::AgentPresetOption {
                    id: option.id.clone(),
                    name: option.name.clone(),
                    description: option.description.clone(),
                })
                .collect(),
            current: state.current.clone(),
            error: state.error.as_ref().map(|error| match error {
                SeatError::Message(message) => view_model::SeatError::Message(message.clone()),
                SeatError::Refusal(refusal) => view_model::SeatError::Refused {
                    preset: view_model::AgentPresetOption {
                        id: refusal.preset.id.clone(),
                        name: refusal.preset.name.clone(),
                        description: refusal.preset.description.clone(),
                    },
                    reason: refusal.reason.clone(),
                },
            }),
            busy: state.busy,
            introduce: state.introduce,
        }
    }

    /// Publish the active session shape consumed by the seat and ask the seat to
    /// settle a staged preset when the shape changes (the session-list subscription
    /// in the oracle). The cell is one small summary, not a transcript/cache copy.
    fn sync_agent_preset_current_session(&self, cx: &mut Context<Self>) -> Option<SeatSession> {
        let next = {
            let runtime = self.runtime.read(cx);
            runtime
                .sessions
                .as_ref()
                .zip(runtime.active_session_id.as_ref())
                .and_then(|(sessions, id)| {
                    let summary = sessions.list_snapshot().by_id.get(id)?.clone();
                    Some(SeatSession {
                        id: dsh_client_ui_agent_preset::units::u154b::SessionId(
                            id.as_str().to_owned(),
                        ),
                        blank: summary.blank,
                        agent_preset: summary
                            .projection_values
                            .as_ref()
                            .and_then(|values| values.get("agentPreset"))
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                    })
                })
        };
        if self.agent_preset_current_session.borrow().as_ref() != next.as_ref() {
            *self.agent_preset_current_session.borrow_mut() = next.clone();
            let seat = self.agent_preset_seat_controller.clone();
            cx.spawn(async move |_, _| {
                seat.apply().await;
            })
            .detach();
        }
        next
    }

    /// Coalesce Coding Tools reconciliation exactly as the oracle's request
    /// counter does: overlapping invalidations settle one in-flight pass, then
    /// rerun once when the latest values changed underneath it.
    fn reconcile_agent_preset_coding_tools(&self, cx: &mut Context<Self>) {
        self.agent_preset_reconcile_requested.set(
            self.agent_preset_reconcile_requested
                .get()
                .saturating_add(1),
        );
        if self.agent_preset_reconcile_running.replace(true) {
            return;
        }
        let section = self.agent_preset_section_controller.clone();
        let developer_tools = self.agent_preset_developer_tools.clone();
        let requested = self.agent_preset_reconcile_requested.clone();
        let running = self.agent_preset_reconcile_running.clone();
        let form = self.agent_preset_form.clone();
        let seat = self.agent_preset_seat_controller.clone();
        let roster = self.agent_preset_roster_controller.clone();
        let should_reset = move || !*developer_tools.snapshot();
        cx.spawn(async move |_, _| {
            loop {
                let generation = requested.get();
                let revision = form.snapshot().revision;
                section.reconcile_coding_tools(&should_reset).await;
                if form.snapshot().revision != revision {
                    seat.load().await;
                    roster.load().await;
                }
                if requested.get() == generation {
                    break;
                }
            }
            running.set(false);
        })
        .detach();
    }

    /// Re-read the live roster after a reconnect/settings invalidation. Loads are
    /// coalesced inside their controllers; the section is refreshed only after it
    /// has been shown, matching the oracle's idle-surface rule.
    fn reload_agent_preset_surfaces(&self, cx: &mut Context<Self>) {
        let roster = self.agent_preset_roster_controller.clone();
        cx.spawn(async move |_, _| roster.load().await).detach();
        if self
            .agent_preset_section_controller
            .store()
            .snapshot()
            .status
            != dsh_client_ui_agent_preset::units::u154b::section_store::SectionStatus::Idle
        {
            let section = self.agent_preset_section_controller.clone();
            cx.spawn(async move |_, _| section.load().await).detach();
        }
        let seat = self.agent_preset_seat_controller.clone();
        cx.spawn(async move |_, _| seat.load().await).detach();
        self.reconcile_agent_preset_coding_tools(cx);
    }

    fn unmount_agent_preset_section(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.agent_preset_section.update(cx, |view, cx| {
            view.unmount(window, cx);
        });
    }

    fn handle_settings_gesture(
        &mut self,
        gesture: settings_shell::Gesture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use settings_shell::Gesture as G;
        match gesture {
            G::Open => {
                self.settings_state.open();
                self.ensure_remote_connection_probe(cx);
                self.request_settings_describe(cx);
            }
            G::Close => {
                self.unmount_agent_preset_section(window, cx);
                if self.settings_state.active_id.as_deref() == Some("remote-connection") {
                    self.leave_remote_connection_settings();
                }
                self.desktop_channel_menu_open = false;
                self.settings_state.close();
            }
            G::SelectSection(id) => {
                if id == "plugins" {
                    // The Plugins entry owns no settings page: selecting it closes
                    // Settings and opens the Plugins panel, matching the oracle's
                    // PluginsSettingsLink navigation contract.
                    self.unmount_agent_preset_section(window, cx);
                    self.settings_state.close();
                    self.sidebar_open = true;
                    self.sidebar_state.collapsed = false;
                    self.sidebar_state.select_panel("plugins");
                } else {
                    if self.settings_state.active_id.as_deref() == Some("agent-presets")
                        && id != "agent-presets"
                    {
                        self.unmount_agent_preset_section(window, cx);
                    }
                    if self.settings_state.active_id.as_deref() == Some("remote-connection")
                        && id != "remote-connection"
                    {
                        self.leave_remote_connection_settings();
                    }
                    self.settings_state.select(id.clone());
                    if id == "remote-connection" {
                        self.activate_remote_connection_settings(cx);
                    }
                    self.request_section_data(&id, cx);
                }
            }
            G::OpenSection(id) => {
                self.settings_state.open();
                self.ensure_remote_connection_probe(cx);
                self.settings_state.select(id.clone());
                if id == "remote-connection" {
                    self.activate_remote_connection_settings(cx);
                }
                self.request_section_data(&id, cx);
            }
            G::OpenOnboarding(id) => {
                self.unmount_agent_preset_section(window, cx);
                self.settings_state.request_onboarding(id);
            }
            G::OpenSettingsDocument => {
                if self.settings_document.begin_open() {
                    self.host_bridge.spawn_rpc_named(
                        "settings/openSettingsDocument",
                        json!({}),
                        self.host_events.clone(),
                    );
                }
            }
            G::ToggleDeveloperTools(enabled) => {
                self.developer_tools = enabled;
                self.agent_preset_developer_tools.set(enabled);
                if !enabled {
                    *self.agent_preset_stage.borrow_mut() = AgentPresetStage::default();
                    let seat = self.agent_preset_seat_controller.clone();
                    cx.spawn(async move |_, _| {
                        seat.apply().await;
                    })
                    .detach();
                }
                self.reconcile_agent_preset_coding_tools(cx);
                self.persist_setting("ui-settings", "enabled", json!(enabled));
            }
            G::SelectDesktopChannel(channel) => {
                self.desktop_channel_menu_open = false;
                if let Some(revision) = self.settings_desktop_channel.begin_select(channel) {
                    let bridge = self.desktop_channel_bridge.clone();
                    cx.spawn(async move |entity, cx| {
                        let result = DesktopChannelBridge::set(bridge.as_ref(), channel).await;
                        let _ = entity.update(cx, |this, cx| {
                            this.settings_desktop_channel
                                .finish_select(revision, Some(result));
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            G::ToggleDesktopChannelMenu => {
                self.desktop_channel_menu_open = !self.desktop_channel_menu_open;
            }
            G::DismissChannelNotice(sequence) => {
                self.settings_desktop_channel.dismiss_notice(sequence);
            }
            G::OpenDesktopUpdate => {
                if let Some(operation) = self.desktop_update_source.begin_open() {
                    self.settings_desktop_update = self.desktop_update_source.view().clone();
                    let bridge = self.desktop_update_bridge.clone();
                    cx.spawn(async move |entity, cx| {
                        let opened = bridge.open_result().await;
                        let _ = entity.update(cx, |this, cx| {
                            this.desktop_update_source.finish_open(operation, !opened);
                            this.settings_desktop_update =
                                this.desktop_update_source.view().clone();
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            G::Reconnect => {
                self.connection_indicator = Some(ConnectionIndicatorState::Connecting);
                self.reload_agent_preset_surfaces(cx);
                self.request_settings_describe(cx);
            }
            G::DismissReleasePrompt => {
                self.host_release_tracker.dismiss();
            }
            G::ReloadPage => {
                self.host_release_tracker.dismiss();
                spawn_relaunch_trampoline();
                cx.dispatch_action(&Quit);
            }
        }
        cx.notify();
    }

    fn shortcut_modal(&self, cx: &App) -> Option<String> {
        if self.account_ui.read(cx).overlay_blocks_shell() {
            return Some("other".to_owned());
        }
        self.settings_state.open.then(|| "settings".to_owned())
    }

    fn shortcut_region(&self, window: &Window, cx: &App) -> ShortcutRegion {
        if self.terminal_focus.contains_focused(window, cx) {
            return ShortcutRegion::Terminal;
        }
        let composer_focus = self.composer.read(cx).editor().read(cx).focus_handle(cx);
        if composer_focus.contains_focused(window, cx)
            || self.operation_focus.contains_focused(window, cx)
        {
            return ShortcutRegion::Editable;
        }
        ShortcutRegion::Page
    }

    fn shortcut_context(
        &self,
        source: ShortcutSource,
        window: &Window,
        cx: &App,
    ) -> ShortcutContext {
        ShortcutContext {
            source: Some(source),
            region: self.shortcut_region(window, cx),
            modal: self.shortcut_modal(cx),
            target: None,
        }
    }

    fn shortcut_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let identity = gpui_key_identity(&event.keystroke);
        if self.shortcut_recording_active
            || identity.code.is_empty()
            || identity.composition
            || identity.alt_graph
        {
            return;
        }
        // Oracle stop-shortcut input is fixed window input, not a bubble-phase
        // fallback after editable children. Route Escape during capture so an
        // input/search/edit surface cannot consume the first press before the
        // double-press sequence sees it.
        if identity.code == "Escape" {
            self.escape_key_down(event, window, cx);
            return;
        }
        if matches!(
            identity.code.as_str(),
            "ControlLeft"
                | "ControlRight"
                | "AltLeft"
                | "AltRight"
                | "ShiftLeft"
                | "ShiftRight"
                | "MetaLeft"
                | "MetaRight"
        ) {
            return;
        }
        if !event.is_held {
            self.shortcut_held.insert(identity.code.clone());
        }
        let second_code = self
            .shortcut_held
            .iter()
            .find(|code| code.as_str() != identity.code)
            .cloned();
        let modifiers = event.keystroke.modifiers;
        let gesture = gesture_from_native_input(
            identity.code,
            second_code,
            modifiers.control,
            modifiers.alt,
            modifiers.shift,
            modifiers.platform,
            event.is_held,
        );
        let context = self.shortcut_context(ShortcutSource::Keyboard, window, cx);
        let mut consumed = false;
        let dispatch = self
            .shortcut_system
            .registry
            .dispatch(&gesture, &context, || consumed = true);
        if consumed || !matches!(dispatch, ShortcutDispatch::Pass) {
            cx.stop_propagation();
        }
    }

    fn shortcut_key_up(&mut self, event: &KeyUpEvent, _: &mut Window, _: &mut Context<Self>) {
        let identity = gpui_key_identity(&event.keystroke);
        self.shortcut_held.remove(&identity.code);
        if identity.code == "MetaLeft" || identity.code == "MetaRight" {
            self.shortcut_held.clear();
        }
    }

    fn sync_shortcut_catalog_locale(&mut self, cx: &App) {
        let locale = cx.global::<Catalog>().locale();
        let copy_locale = self
            .shortcut_system
            .copy
            .read()
            .expect("shortcut copy catalog poisoned")
            .locale();
        if copy_locale != locale {
            self.shortcut_system
                .copy
                .write()
                .expect("shortcut copy catalog poisoned")
                .set_locale(locale);
            self.shortcut_system.registry.refresh_labels(None);
        }
    }

    fn settings_shortcut(&self) -> SettingsShortcutPresentation {
        self.shortcut_system
            .registry
            .catalog()
            .into_iter()
            .find(|row| row.id.0.as_str() == "settings.open")
            .map(|row| SettingsShortcutPresentation {
                keys: row.keys,
                aria: row.aria,
            })
            .unwrap_or_else(|| settings_open_shortcut(Platform::current()))
    }

    fn open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        let context = self.shortcut_context(ShortcutSource::Menu, window, cx);
        self.shortcut_system
            .registry
            .invoke(&ShortcutCommandId::from("settings.open"), &context);
    }

    fn open_shortcut_reference(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shortcut_reference.update(cx, |reference, cx| {
            reference.show(window, cx);
        });
    }

    fn shortcut_write_revision(write: &ShortcutWrite) -> u64 {
        match write {
            ShortcutWrite::Set { revision, .. }
            | ShortcutWrite::Reset { revision, .. }
            | ShortcutWrite::ResetAll { revision } => *revision,
        }
    }

    fn handle_shortcut_write(&mut self, write: ShortcutWrite, cx: &mut Context<Self>) {
        let config = self.shortcut_system.registry.config();
        if config.sequence != Self::shortcut_write_revision(&write) {
            self.shortcut_settlements
                .push((write, shortcut_ui::SaveResult::Stale));
            cx.notify();
            return;
        }
        let edit = shortcuts::edit_for_write(&write);
        let revision = config.revision.clone();
        let persistence = Arc::clone(&self.shortcut_system.persistence);
        let handle = self.runtime_handle.clone();
        cx.spawn(async move |this, cx| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            handle.spawn(async move {
                let result = persistence.edit(edit, &revision).await;
                let _ = tx.send(result);
            });
            if let Ok(result) = rx.await {
                let result = shortcuts::save_result(result);
                let _ = this.update(cx, |this, cx| {
                    this.shortcut_settlements.push((write, result));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn sync_shortcut_reference(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let locale = cx.global::<Catalog>().locale();
        let copy_locale = self
            .shortcut_system
            .copy
            .read()
            .expect("shortcut copy catalog poisoned")
            .locale();
        if copy_locale != locale {
            self.shortcut_system
                .copy
                .write()
                .expect("shortcut copy catalog poisoned")
                .set_locale(locale);
            self.shortcut_system.registry.refresh_labels(None);
        }
        if self.shortcut_recording_acknowledge {
            self.shortcut_recording_acknowledge = false;
            self.shortcut_reference.update(cx, |reference, cx| {
                reference.recording_acknowledged(true, window, cx);
            });
        }
        if self.shortcut_open_requested {
            self.shortcut_open_requested = false;
            self.open_shortcut_reference(window, cx);
        }
        let snapshot = shortcuts::snapshot(&self.shortcut_system.registry);
        let fingerprint = shortcuts::fingerprint(&snapshot, locale);
        if self.shortcut_projection != Some(fingerprint) {
            self.shortcut_projection = Some(fingerprint);
            self.shortcut_reference.update(cx, |reference, cx| {
                reference.project(snapshot, locale, window, cx);
            });
        }
        let settlements = std::mem::take(&mut self.shortcut_settlements);
        for (write, result) in settlements {
            self.shortcut_reference.update(cx, |reference, cx| {
                reference.settle(&write, result, window, cx);
            });
        }
    }

    fn escape_close_surface_open(&self, window: &Window) -> bool {
        self.terminal_shell_menu_open
            || self.settings_state.open
            || self.sidebar_state.more_open
            || (SidebarPresentation::for_viewport(f32::from(window.viewport_size().width))
                == SidebarPresentation::Drawer
                && self.sidebar_open)
    }

    fn escape_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let identity = gpui_key_identity(&event.keystroke);
        if identity.code != "Escape" {
            return;
        }
        stop_trace(format!(
            "escape key target resolution start held={} composing={}",
            event.is_held, identity.composition
        ));
        let modifiers = event.keystroke.modifiers;
        let plain = !event.is_held
            && !identity.composition
            && !modifiers.control
            && !modifiers.alt
            && !modifiers.shift
            && !modifiers.platform;
        // Browser menu/dialog handlers run before fixed window input and mark
        // Escape default-prevented. Preserve that ownership explicitly so an
        // open shell surface is closed rather than arming turn cancellation.
        if plain && self.escape_close_surface_open(window) {
            self.stop_sequence.reset();
            self.close_drawer_surface(window, cx);
            cx.stop_propagation();
            return;
        }
        let region = self.shortcut_region(window, cx);
        if region == ShortcutRegion::Terminal {
            stop_trace("escape filtered region=Terminal; sequence reset without consumption");
            self.stop_sequence.reset();
            return;
        }
        let filtered = event.is_held
            || identity.composition
            || modifiers.control
            || modifiers.alt
            || modifiers.shift
            || modifiers.platform
            || self.shortcut_modal(cx).is_some();
        if filtered {
            stop_trace(format!(
                "escape filtered held={} composing={} ctrl={} alt={} shift={} platform={} modal={} region={:?}",
                event.is_held,
                identity.composition,
                modifiers.control,
                modifiers.alt,
                modifiers.shift,
                modifiers.platform,
                self.shortcut_modal(cx).is_some(),
                region
            ));
            self.stop_sequence.reset();
            self.close_drawer_surface(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.composer_stats_open != ComposerStatsOpen::default()
            || !self.usage_open_turns.is_empty()
        {
            self.close_stats_popover_on_escape(event, cx);
            cx.stop_propagation();
            return;
        }
        let target = {
            let runtime = self.runtime.read(cx);
            runtime.session.as_ref().and_then(|session| {
                let snapshot = session.snapshot();
                let pending_interaction = session
                    .projections
                    .get("inbox")
                    .map(|inbox| decode_inbox_projection(&inbox))
                    .is_some_and(|inbox| {
                        inbox.next_step.iter().any(HubQueuedMessage::is_user_source)
                    });
                if !snapshot.running
                    || snapshot.removed
                    || pending_interaction
                    || snapshot
                        .subagent
                        .as_ref()
                        .is_some_and(|address| address.mode != api::SubagentMode::Continuable)
                {
                    return None;
                }
                Some((
                    snapshot.session_id.to_string(),
                    runtime.running_turn_id?,
                    runtime.session_generation,
                ))
            })
        };
        let Some((session_id, turn, generation)) = target else {
            let runtime = self.runtime.read(cx);
            let state = runtime.session.as_ref().map(|session| {
                let snapshot = session.snapshot();
                (
                    snapshot.running,
                    snapshot.removed,
                    snapshot.subagent.as_ref().map(|address| address.mode),
                    runtime.running_turn_id,
                    runtime.session_generation,
                )
            });
            stop_trace(format!("escape target unavailable state={state:?}"));
            self.stop_sequence.reset();
            self.close_drawer_surface(window, cx);
            cx.stop_propagation();
            return;
        };
        let events = self.host_events.clone();
        let cancel = Arc::new(move || {
            let delivered = events
                .send(HostEvent {
                    method: "session/cancel-request",
                    result: Ok(json!({ "generation": generation })),
                })
                .is_ok();
            stop_trace(format!(
                "double escape matched; host cancel enqueue generation={generation} delivered={delivered}"
            ));
        }) as Arc<dyn Fn() + Send + Sync>;
        let composer_focused = self
            .composer
            .read(cx)
            .editor()
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx);
        let region = if composer_focused { 1 } else { 2 };
        let cancelled = self.stop_sequence.press(stop_sequence::StopTarget {
            session_id: session_id.clone(),
            turn,
            generation,
            region,
            cancel,
        });
        stop_trace(format!(
            "stop press session={session_id} turn={turn} generation={generation} region={region} cancelled={cancelled}"
        ));
        cx.stop_propagation();
    }

    fn begin_settings_open(&mut self, cx: &mut Context<Self>) {
        if !self.settings_state.open {
            self.settings_focus_pending = true;
            InputModality::set(cx, InputModality::Pointer);
        }
        self.settings_state.open();
    }

    fn open_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings_state.open {
            self.settings_previous_focus = window.focused(cx);
        }
        self.begin_settings_open(cx);
    }

    fn close_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_panel_focus.panel.contains_focused(window, cx) {
            if let Some(previous) = &self.settings_previous_focus {
                previous.focus(window);
            } else {
                window.blur();
            }
        }
        self.settings_previous_focus = None;
        self.settings_focus_pending = false;
        self.settings_state.close();
    }

    /// Fold durable session events into the central Conversation engine and
    /// synchronize keyed workflow surfaces. Remote session wiring uses this
    /// seam for a contiguous event window.
    pub fn apply_session_events(
        &mut self,
        events: Vec<CentralEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trajectory_events = events.clone();
        if let Err(error) = self.central_engine.replace_window(events) {
            eprintln!("dsh-gpui: conversation engine rejected window: {error}");
        }
        self.sync_trajectory_events(&trajectory_events, cx);
        self.sync_workflow_panels(window, cx);
        cx.notify();
    }

    /// Append one contiguous live tail event to the central engine.
    #[allow(dead_code)]
    pub fn append_session_event(
        &mut self,
        event: CentralEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.central_engine.append(event) {
            Ok(true) => {
                self.sync_workflow_panels(window, cx);
                cx.notify();
            }
            Ok(false) => {}
            Err(error) => {
                eprintln!("dsh-gpui: conversation engine rejected event: {error}");
            }
        }
    }

    /// Oracle-equivalent cross-view inspect handoff: activate Trajectory and
    /// hand the opaque call identity to the inspection-capable view. The
    /// trajectory view acknowledges application through `InspectApplied`.
    fn open_trajectory_inspect(&mut self, call_id: impl Into<String>, cx: &mut Context<Self>) {
        self.pending_trajectory_inspect_call_id = Some(call_id.into());
        self.session_view = NativeSessionView::Trajectory;
        cx.notify();
    }

    fn sync_trajectory_events(&mut self, events: &[CentralEvent], cx: &mut Context<Self>) {
        let locale = cx
            .try_global::<Catalog>()
            .map_or(Locale::En, |catalog| catalog.locale());
        let turns = native_trajectory_turns(events, locale);
        self.trajectory_table.update(cx, |table, cx| {
            table.update_snapshot(
                TrajectoryTableSnapshot {
                    turns,
                    inspect_call_id: self.pending_trajectory_inspect_call_id.clone(),
                    string_wrapping_default: true,
                    ..TrajectoryTableSnapshot::default()
                },
                cx,
            );
        });
    }

    fn sync_workflow_panels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nodes = self.central_engine.view_nodes("chat");
        let mut live = std::collections::HashSet::new();
        for node in &nodes {
            let Some(plan) = dsh_client_central_workflows::WorkflowChatNodePlan::from_node(node)
            else {
                continue;
            };
            live.insert(plan.node_key.clone());
            if let Some(entity) = self.workflow_panels.get(&plan.node_key) {
                let data = plan.data.clone();
                entity.update(cx, |panel, cx| {
                    panel.update_data(data, window, cx);
                });
                continue;
            }
            let parent = self.session_id.clone();
            let navigations = self.pending_navigations.clone();
            let open_session: dsh_client_ui_workflow_run::units::u156c::OpenSession =
                Rc::new(move |address: SubagentAddress| {
                    navigations.borrow_mut().push(address);
                });
            let key = plan.node_key.clone();
            let entity = cx.new(|cx| {
                WorkflowRunPanel::new(key, plan.data.clone(), parent, open_session, window, cx)
            });
            self.workflow_panels.insert(plan.node_key, entity);
        }
        self.workflow_panels.retain(|key, _| live.contains(key));
    }

    /// Drain recorded subagent-navigation intents for the workspace/session
    /// owner once real session navigation is bound.
    #[allow(dead_code)]
    pub fn take_pending_navigations(&self) -> Vec<SubagentAddress> {
        std::mem::take(&mut *self.pending_navigations.borrow_mut())
    }

    fn toggle_files(&mut self, _: &ToggleFiles, _: &mut Window, cx: &mut Context<Self>) {
        self.open_files_page();
        self.sync_workspace_watch(cx);
        cx.notify();
    }

    fn navigator_changed(&mut self, navigator: Entity<FilesNavigatorView>, cx: &mut Context<Self>) {
        let (selected, query, expanded, excluded_paths, include_hidden, respect_gitignore) = {
            let view = navigator.read(cx);
            (
                view.controller.state().selected.clone(),
                view.controller.state().query.clone(),
                view.controller.state().expanded.clone(),
                view.search_excluded_paths(),
                view.controller.state().show_hidden,
                view.respect_gitignore(),
            )
        };
        let search_preferences_changed = excluded_paths != self.files_search_excluded_paths
            || include_hidden != self.files_search_include_hidden
            || respect_gitignore != self.files_search_respect_gitignore;
        self.files_search_excluded_paths = excluded_paths;
        self.files_search_include_hidden = include_hidden;
        self.files_search_respect_gitignore = respect_gitignore;
        if expanded != self.loaded_dirs {
            self.loaded_dirs = expanded;
            self.sync_workspace_watch(cx);
            self.refresh_workspace(cx);
        }
        if query != self.files_query || search_preferences_changed {
            self.files_query = query.clone();
            if query.trim().is_empty() {
                self.search_generation = self.search_generation.wrapping_add(1);
                self.pending_search = None;
                let entries = self.base_entries.clone();
                self.apply_file_entries(entries, false, cx);
            } else {
                self.spawn_workspace_search(query, cx);
            }
        }
        if selected != self.selected_file {
            if let Some(path) = selected {
                self.select_workspace_file(path, cx);
            }
        }
    }

    fn apply_file_entries(
        &mut self,
        entries: Vec<WorkspaceEntry>,
        truncated: bool,
        cx: &mut Context<Self>,
    ) {
        self.workspace_truncated = truncated;
        let searching = !self.files_query.trim().is_empty();
        self.files_navigator.update(cx, move |view, cx| {
            let expand: Vec<String> = if searching {
                entries
                    .iter()
                    .filter(|entry| entry.kind == FileEntryKind::Directory)
                    .map(|entry| entry.path.clone())
                    .collect()
            } else {
                Vec::new()
            };
            view.controller.replace_entries(entries);
            view.controller.set_truncated(truncated);
            for path in expand {
                view.controller.expand(&path);
            }
            cx.notify();
        });
    }

    /// Own the workspace watch for the current backend and visible targets.
    /// There is deliberately no polling fallback: the oracle reports
    /// `watch-unsupported` while reads and manual reload stay available.
    fn sync_workspace_watch(&mut self, cx: &mut Context<Self>) {
        let Some(backend) = self.workspace.clone() else {
            if self.workspace_watch.take().is_some() {
                self.workspace_watch_generation = self.workspace_watch_generation.wrapping_add(1);
            }
            return;
        };
        let replace = self
            .workspace_watch
            .as_ref()
            .is_none_or(|watch| !watch.same_backend(&backend));
        if replace {
            self.workspace_watch = None;
            self.workspace_watch_generation = self.workspace_watch_generation.wrapping_add(1);
            match WorkspaceFileWatch::start(backend.clone()) {
                Ok((watch, events)) => {
                    self.workspace_watch = Some(watch);
                    let generation = self.workspace_watch_generation;
                    cx.spawn(async move |this, cx| {
                        let mut events = events;
                        while events.recv().await.is_some() {
                            let keep_watching = this
                                .update(cx, |this, cx| {
                                    if this.workspace_watch_generation != generation {
                                        return false;
                                    }
                                    this.handle_workspace_watch_event(cx);
                                    true
                                })
                                .unwrap_or(false);
                            if !keep_watching {
                                break;
                            }
                        }
                    })
                    .detach();
                }
                Err(error) => {
                    self.workspace_error = Some(error);
                    return;
                }
            }
        }

        let empty = BTreeSet::new();
        let tree_enabled = self.files_open;
        let expanded = if tree_enabled {
            &self.loaded_dirs
        } else {
            &empty
        };
        let document = self.selected_file.clone();
        let sync = self
            .workspace_watch
            .as_mut()
            .map(|watch| watch.sync(tree_enabled, expanded, document.as_deref()));
        match sync {
            Some(Ok(true)) => {
                self.workspace_status = Some(
                    "Automatic workspace refresh is bounded to 256 watched targets; use Reload for omitted directories."
                        .into(),
                );
            }
            Some(Ok(false)) => {}
            Some(Err(error)) => {
                self.workspace_error = Some(format!("workspace watch unavailable: {error}"));
            }
            None => {}
        }
    }

    fn handle_workspace_watch_event(&mut self, cx: &mut Context<Self>) {
        let invalidation = self
            .workspace_watch
            .as_mut()
            .map(|watch| watch.drain_invalidation());
        let Some(invalidation) = invalidation else {
            return;
        };
        if let Some(error) = invalidation.error {
            self.workspace_error = Some(format!("workspace watch failed: {error}"));
        }
        // Target types can change across delete/recreate. Re-resolve before the
        // next event batch, matching the oracle's stat-driven target semantics.
        self.sync_workspace_watch(cx);
        if invalidation.tree && self.files_open {
            self.refresh_workspace(cx);
        }
        if invalidation.document {
            self.poll_selected_document(cx);
        }
    }

    fn refresh_workspace(&mut self, cx: &mut Context<Self>) {
        let Some(backend) = self.workspace.clone() else {
            return;
        };
        self.scan_generation = self.scan_generation.wrapping_add(1);
        let generation = self.scan_generation;
        if self.scan_in_flight {
            self.scan_pending = true;
            return;
        }
        self.scan_in_flight = true;
        self.scan_pending = false;
        self.files_navigator.update(cx, |view, cx| {
            view.controller.set_root_loading(true);
            cx.notify();
        });
        let expanded: Vec<String> = self.loaded_dirs.iter().cloned().collect();
        cx.spawn(async move |this, cx| {
            let scan = cx
                .background_executor()
                .spawn(async move { backend.scan_visible(&expanded) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.scan_in_flight = false;
                this.files_navigator.update(cx, |view, cx| {
                    view.controller.set_root_loading(false);
                    cx.notify();
                });
                if generation == this.scan_generation {
                    match scan {
                        Ok(scan) => {
                            this.workspace_error = None;
                            this.base_entries = scan.entries.clone();
                            if this.files_query.trim().is_empty() {
                                this.apply_file_entries(scan.entries, scan.truncated, cx);
                            } else {
                                let query = this.files_query.clone();
                                this.spawn_workspace_search(query, cx);
                            }
                        }
                        Err(error) => this.workspace_error = Some(error),
                    }
                }
                let pending = this.scan_pending;
                this.scan_pending = false;
                if pending {
                    this.refresh_workspace(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn poll_selected_document(&mut self, cx: &mut Context<Self>) {
        if self.document_poll_in_flight {
            return;
        }
        let (Some(path), Some(backend)) = (self.selected_file.clone(), self.workspace.clone())
        else {
            return;
        };
        self.document_poll_in_flight = true;
        let known = self.preview_tab.version.clone();
        let workspace_generation = self.file_workspace_generation;
        let poll_path = path.clone();
        let generation = self.document_generation;
        let selected_path = path.clone();
        cx.spawn(async move |this, cx| {
            let version = cx
                .background_executor()
                .spawn(async move { backend.version(&poll_path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.document_poll_in_flight = false;
                if workspace_generation != this.file_workspace_generation
                    || this.selected_file.as_deref() != Some(path.as_str())
                {
                    return;
                }
                if generation != this.document_generation
                    || this.selected_file.as_deref() != Some(selected_path.as_str())
                    || !this.preview_tab.auto_refresh
                {
                    return;
                }
                match version {
                    Ok(Some(version)) if Some(&version) != known.as_ref() => {
                        this.load_selected_document(cx);
                    }
                    Ok(None) if this.preview_tab.failure.is_none() => {
                        this.preview_tab.failure = Some(RemoteFailure::new(
                            "workspace-file/absent",
                            "file is absent",
                        ));
                        this.preview_tab.loading = false;
                        this.update_document_snapshot(cx);
                    }
                    _ => {}
                }
            });
        })
        .detach();
    }

    fn spawn_workspace_search(&mut self, query: String, cx: &mut Context<Self>) {
        let Some(backend) = self.workspace.clone() else {
            return;
        };
        self.search_generation = self.search_generation.wrapping_add(1);
        let generation = self.search_generation;
        if self.search_in_flight {
            self.pending_search = Some(query);
            return;
        }
        self.search_in_flight = true;
        let excluded_paths = self.files_search_excluded_paths.clone();
        let include_hidden = self.files_search_include_hidden;
        let respect_gitignore = self.files_search_respect_gitignore;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            let search_backend = backend.clone();
            let search_query = query.clone();
            let scan = cx
                .background_executor()
                .spawn(async move {
                    search_backend.search_entries_with_options(
                        &search_query,
                        &excluded_paths,
                        include_hidden,
                        respect_gitignore,
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.search_in_flight = false;
                if generation == this.search_generation && this.files_query == query {
                    match scan {
                        Ok(scan) => {
                            this.workspace_error = None;
                            this.apply_file_entries(scan.entries, scan.truncated, cx);
                        }
                        Err(error) => this.workspace_error = Some(error),
                    }
                }
                let pending = this.pending_search.take();
                if let Some(pending) = pending {
                    this.spawn_workspace_search(pending, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_document_data(
        backend: &WorkspaceBackend,
        path: &str,
        implementation: &DocumentPreviewDefinition,
    ) -> Result<TextTabState, RemoteFailure> {
        let mut tab = TextTabState {
            mode: Some(implementation.loading),
            content_renderer_id: Some(implementation.id.clone()),
            loading: true,
            ..TextTabState::default()
        };
        let result =
            match implementation.loading {
                DocumentLoadMode::TextPages => {
                    backend
                        .read_text_page(path)
                        .map(|(text, lines, eof, version)| {
                            tab.version = Some(version);
                            tab.eof = eof;
                            tab.pages.insert(
                                1,
                                TextPage {
                                    text,
                                    lines: lines as u32,
                                },
                            );
                        })
                }
                DocumentLoadMode::BytesComplete => backend
                    .read_bytes(path, BINARY_PREVIEW_BYTES)
                    .map(|(data, version)| {
                        let absolute_path = backend
                            .absolute_child(path)
                            .map(|path| path.display().to_string())
                            .unwrap_or_else(|_| path.to_string());
                        tab.version = Some(version.clone());
                        tab.complete = Some(DocumentFileBytes {
                            absolute_path,
                            version,
                            data,
                        });
                        tab.eof = true;
                    }),
                DocumentLoadMode::Renderer => Ok(()),
            };
        tab.loading = false;
        if let Err(message) = result {
            tab.failure = Some(RemoteFailure::new("workspace-file/read-failed", message));
        }
        Ok(tab)
    }

    fn implementation_for(&self, path: &str) -> DocumentPreviewDefinition {
        let candidates = matching_document_previews(&self.preview_definitions, path);
        if let Some(active) = self.active_preview_id.as_deref() {
            if let Some(found) = candidates.iter().find(|candidate| candidate.id == active) {
                return found.clone();
            }
        }
        if let Some(first) = candidates.first() {
            return first.clone();
        }
        self.preview_definitions
            .iter()
            .find(|definition| definition.id.ends_with("/text"))
            .or_else(|| self.preview_definitions.last())
            .expect("builtin document previews include text")
            .clone()
    }

    fn update_document_snapshot(&mut self, cx: &mut Context<Self>) {
        let snapshot = if let Some(path) = self.selected_file.clone() {
            let mut implementations = matching_document_previews(&self.preview_definitions, &path);
            if implementations.is_empty() {
                implementations.push(self.implementation_for(&path));
            }
            let active = self
                .active_preview_id
                .as_deref()
                .and_then(|active| {
                    implementations
                        .iter()
                        .find(|implementation| implementation.id == active)
                        .cloned()
                })
                .or_else(|| implementations.first().cloned());
            let content = document_content(&self.preview_tab);
            let data = active.as_ref().map_or_else(
                || DocumentData::None,
                |implementation| {
                    derive_document_data(
                        implementation,
                        &path,
                        content.as_ref(),
                        ExcelLimits::default(),
                        None,
                    )
                },
            );
            DocumentPreviewSnapshot {
                tab_id: format!("file:{path}"),
                title: path.rsplit('/').next().unwrap_or(path.as_str()).into(),
                path: path.clone(),
                implementations,
                active_implementation: active,
                tab: Some(self.preview_tab.clone()),
                zoom: self.preview_zoom,
                data,
                active_failure: self.preview_tab.failure.clone(),
                selected_sheet: 0,
            }
        } else {
            DocumentPreviewSnapshot::default()
        };
        self.document_preview.update(cx, |view, cx| {
            view.update_snapshot(snapshot, cx);
        });
    }

    fn load_selected_document(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.selected_file.clone() else {
            self.update_document_snapshot(cx);
            return;
        };
        let Some(backend) = self.workspace.clone() else {
            return;
        };
        let implementation = self.implementation_for(&path);
        self.active_preview_id = Some(implementation.id.clone());
        self.preview_tab = TextTabState {
            mode: Some(implementation.loading),
            content_renderer_id: Some(implementation.id.clone()),
            loading: true,
            ..TextTabState::default()
        };
        self.update_document_snapshot(cx);
        self.document_generation = self.document_generation.wrapping_add(1);
        let generation = self.document_generation;
        if self.document_in_flight {
            self.pending_document_load = true;
            return;
        }
        self.document_in_flight = true;
        cx.spawn(async move |this, cx| {
            let load_path = path.clone();
            let load_implementation = implementation.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    Self::load_document_data(&backend, &load_path, &load_implementation)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.document_in_flight = false;
                if generation == this.document_generation {
                    match result {
                        Ok(tab) => this.preview_tab = tab,
                        Err(failure) => {
                            this.preview_tab.loading = false;
                            this.preview_tab.failure = Some(failure);
                        }
                    }
                    this.update_document_snapshot(cx);
                }
                let pending = this.pending_document_load;
                this.pending_document_load = false;
                if pending {
                    this.load_selected_document(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Update the document owner for one workspace file without changing tab layout.
    fn activate_document_path(&mut self, path: String, cx: &mut Context<Self>) {
        if self.selected_file.as_deref() == Some(path.as_str()) {
            return;
        }
        self.selected_file = Some(path.clone());
        self.sync_workspace_watch(cx);
        self.preview_zoom = ZoomPreference::default();
        if let Some(workspace) = &self.workspace {
            if let Ok(absolute) = workspace.absolute_child(&path) {
                *self.open_path_cell.borrow_mut() = Some(absolute.display().to_string());
            }
        }
        let selection = path.clone();
        self.files_navigator.update(cx, |view, _cx| {
            view.controller.select(&selection);
        });
        self.update_open_target(cx);
        self.load_selected_document(cx);
        cx.notify();
    }

    /// Open a workspace file through the oracle's `text` resource-claiming tab type.
    /// The complete resource address is both occurrence identity and content key,
    /// so two same-named files remain distinct while repeat opens reveal one tab.
    fn open_workspace_file_preview(&mut self, path: String, cx: &mut Context<Self>) -> String {
        self.activate_document_path(path.clone(), cx);
        let cwd = self
            .workspace
            .as_ref()
            .map(|workspace| workspace.root().display().to_string());
        let address = file_address_for(&self.session_id.0, cwd.as_deref(), &path);
        let title = basename_of(&address);
        let key = self.terminal_sidebar.open_content(
            "text",
            Some(address.clone()),
            Some(address),
            Some(title),
        );
        self.terminal_sidebar.hidden = false;
        cx.notify();
        key
    }

    fn select_workspace_file(&mut self, path: String, cx: &mut Context<Self>) {
        self.activate_document_path(path.clone(), cx);
        if self
            .active_right_tab()
            .is_some_and(|tab| tab.id == "files" || tab.page == "files")
        {
            self.open_workspace_file_preview(path, cx);
        }
    }

    fn open_applications(&self, locale: Locale) -> Vec<OpenTargetApplication> {
        self.open_apps
            .iter()
            .filter_map(|id| {
                let key = app_label_key(id)?;
                Some(OpenTargetApplication {
                    id: id.clone(),
                    name: open_in_app_message(locale, key),
                    icon: None,
                })
            })
            .collect()
    }

    fn update_open_target(&mut self, cx: &mut Context<Self>) {
        let locale = cx
            .try_global::<Catalog>()
            .map_or(Locale::En, |catalog| catalog.locale());
        let applications = self.open_applications(locale);
        let default_id = applications.first().map(|app| app.id.clone());
        let spec = OpenTargetSpec {
            kind: if self.selected_file.is_some() {
                OpenTargetKind::File
            } else {
                OpenTargetKind::Directory
            },
            applications,
            default_id,
            failed: false,
            busy: false,
            loading: false,
            prominent: false,
            shortcut_keys: None,
            execute: self.open_execute.clone(),
            report: self.open_report.clone(),
            refresh: None,
        };
        self.open_target.update(cx, |view, cx| {
            view.update_spec(spec, cx);
        });
        let applications = self.open_applications(locale);
        let session_spec = OpenTargetSpec {
            kind: OpenTargetKind::Directory,
            default_id: applications.first().map(|app| app.id.clone()),
            applications,
            failed: false,
            busy: false,
            loading: false,
            prominent: false,
            shortcut_keys: None,
            execute: self.session_open_execute.clone(),
            report: self.session_open_report.clone(),
            refresh: None,
        };
        self.session_open_target.update(cx, |view, cx| {
            view.update_spec(session_spec, cx);
        });
    }

    fn load_open_apps(&mut self, cx: &mut Context<Self>) {
        let handle = self.runtime_handle.clone();
        cx.spawn(async move |this, cx| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            handle.spawn(async move {
                let _ = tx.send(available_open_apps().await);
            });
            let apps = rx.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.open_apps = apps;
                if this.open_path_cell.borrow().is_none() {
                    if let Some(workspace) = &this.workspace {
                        *this.open_path_cell.borrow_mut() =
                            Some(workspace.root().display().to_string());
                    }
                }
                this.update_open_target(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn spawn_open_workspace_path(
        &mut self,
        workspace_path: &str,
        operation: OpenTargetOperation,
        cx: &mut Context<Self>,
    ) {
        let Some(backend) = self.workspace.clone() else {
            return;
        };
        let path = match backend.absolute_child(workspace_path) {
            Ok(path) => path.display().to_string(),
            Err(error) => {
                self.workspace_error = Some(error);
                cx.notify();
                return;
            }
        };
        let handle = self.runtime_handle.clone();
        let source = self.open_toast_source.clone();
        cx.spawn(async move |this, cx| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            handle.spawn(async move {
                let outcome = open_target_path(&path, operation).await;
                let _ = tx.send(outcome);
            });
            let outcome = rx
                .await
                .unwrap_or(OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError));
            source.report(outcome);
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn spawn_open_selected(&mut self, operation: OpenTargetOperation, cx: &mut Context<Self>) {
        let Some(path) = self.open_path_cell.borrow().clone() else {
            return;
        };
        let handle = self.runtime_handle.clone();
        let source = self.open_toast_source.clone();
        cx.spawn(async move |this, cx| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            handle.spawn(async move {
                let outcome = open_target_path(&path, operation).await;
                let _ = tx.send(outcome);
            });
            let outcome = rx
                .await
                .unwrap_or(OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError));
            source.report(outcome);
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn document_event(&mut self, event: &DocumentPreviewEvent, cx: &mut Context<Self>) {
        match event {
            DocumentPreviewEvent::Reload => self.load_selected_document(cx),
            DocumentPreviewEvent::ToggleWrap => {
                self.preview_tab.wrap = !self.preview_tab.wrap;
                self.update_document_snapshot(cx);
            }
            DocumentPreviewEvent::ToggleAutoRefresh => {
                self.preview_tab.auto_refresh = !self.preview_tab.auto_refresh;
                self.update_document_snapshot(cx);
            }
            DocumentPreviewEvent::FitWidth => {
                self.preview_zoom = ZoomPreference::FitWidth;
                self.update_document_snapshot(cx);
            }
            DocumentPreviewEvent::ZoomFixed(scale) => {
                self.preview_zoom = ZoomPreference::Fixed { scale: *scale };
                self.update_document_snapshot(cx);
            }
            DocumentPreviewEvent::SelectRenderer(id) => {
                self.active_preview_id = Some(id.clone());
                self.load_selected_document(cx);
            }
            DocumentPreviewEvent::OpenExternally => {
                self.spawn_open_selected(OpenTargetOperation::Default, cx);
            }
            DocumentPreviewEvent::Copy => {
                let text = match document_content(&self.preview_tab) {
                    Some(dsh_client_ui_sidebar_documentpreview::units::u164a::face::DocumentContent::Text { text, .. }) => text,
                    _ => self.selected_file.clone().unwrap_or_default(),
                };
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            DocumentPreviewEvent::ZoomIn | DocumentPreviewEvent::ZoomOut => {}
            DocumentPreviewEvent::SelectSheet(index) => {
                self.document_preview.update(cx, |view, cx| {
                    let mut snapshot = view.snapshot().clone();
                    snapshot.selected_sheet = *index;
                    view.update_snapshot(snapshot, cx);
                });
            }
        }
        cx.notify();
    }

    fn begin_file_operation_at(
        &mut self,
        kind: FileOperationKind,
        target: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let draft = match kind {
            FileOperationKind::NewFile | FileOperationKind::NewFolder => String::new(),
            FileOperationKind::Rename | FileOperationKind::Delete => target
                .rsplit('/')
                .next()
                .unwrap_or(target.as_str())
                .to_string(),
        };
        self.file_context_menu = None;
        self.operation = Some(FileOperationState {
            kind,
            target,
            draft,
        });
        window.focus(&self.operation_focus);
        cx.notify();
    }

    fn begin_file_operation(
        &mut self,
        kind: FileOperationKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = self.selected_file.clone();
        let target = match kind {
            FileOperationKind::NewFile | FileOperationKind::NewFolder => selected
                .as_deref()
                .and_then(|path| path.rsplit_once('/').map(|(parent, _)| parent.to_string()))
                .unwrap_or_default(),
            FileOperationKind::Rename | FileOperationKind::Delete => {
                let Some(path) = selected else {
                    self.workspace_status = Some("Select a file first".into());
                    cx.notify();
                    return;
                };
                path
            }
        };
        self.begin_file_operation_at(kind, target, window, cx);
    }

    fn commit_file_operation(&mut self, cx: &mut Context<Self>) {
        let Some(operation) = self.operation.take() else {
            return;
        };
        let Some(backend) = self.workspace.clone() else {
            return;
        };
        let draft = operation.draft.trim().to_string();
        let path = match operation.kind {
            FileOperationKind::NewFile | FileOperationKind::NewFolder => {
                if draft.is_empty() {
                    self.workspace_error = Some("Enter a file name".into());
                    cx.notify();
                    return;
                }
                if operation.target.is_empty() {
                    draft.clone()
                } else {
                    format!("{}/{draft}", operation.target)
                }
            }
            FileOperationKind::Rename | FileOperationKind::Delete => operation.target.clone(),
        };
        match backend.perform_operation(operation.kind, &path, &draft) {
            Ok(message) => {
                self.workspace_status = Some(message);
                self.workspace_error = None;
                if operation.kind == FileOperationKind::Delete
                    && self.selected_file.as_deref() == Some(path.as_str())
                {
                    self.selected_file = None;
                    self.sync_workspace_watch(cx);
                    *self.open_path_cell.borrow_mut() = self
                        .workspace
                        .as_ref()
                        .map(|workspace| workspace.root().display().to_string());
                    self.update_document_snapshot(cx);
                }
                self.refresh_workspace(cx);
            }
            Err(error) => {
                self.workspace_error = Some(error);
            }
        }
        cx.notify();
    }

    fn file_operation_key(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.operation.is_none() {
            return;
        }
        let key = event.keystroke.key.as_str();
        match key {
            "escape" => self.operation = None,
            "enter" => return self.commit_file_operation(cx),
            "backspace" => {
                if let Some(operation) = &mut self.operation {
                    operation.draft.pop();
                }
            }
            "tab" => return,
            _ => {
                if let Some(operation) = &mut self.operation {
                    if let Some(ch) = &event.keystroke.key_char {
                        operation.draft.push_str(ch);
                    }
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn import_external_paths(&mut self, paths: &[std::path::PathBuf], cx: &mut Context<Self>) {
        let Some(backend) = self.workspace.clone() else {
            return;
        };
        let destination = self
            .selected_file
            .as_deref()
            .and_then(|path| path.rsplit_once('/').map(|(parent, _)| parent.to_string()))
            .unwrap_or_default();
        let paths = paths.to_vec();
        let generation = self.file_workspace_generation;
        self.workspace_status = Some("Importing dropped files…".into());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let imported = cx
                .background_executor()
                .spawn(async move { backend.import_paths(&paths, &destination) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.file_workspace_generation {
                    return;
                }
                match imported {
                    Ok(paths) => {
                        this.workspace_status = Some(format!("Imported {} item(s)", paths.len()));
                        this.workspace_error = None;
                        let mentions: Vec<String> = paths
                            .iter()
                            .filter_map(|path| format_mention(path, ReferenceKind::File, true))
                            .collect();
                        if !mentions.is_empty() {
                            this.composer.update(cx, |bar, cx| {
                                bar.editor().update(cx, |input, cx| {
                                    let mut draft = input.draft().text().to_owned();
                                    for mention in mentions {
                                        if !draft.is_empty() && !draft.ends_with([' ', '\n']) {
                                            draft.push(' ');
                                        }
                                        draft.push_str(&mention);
                                    }
                                    input.set_draft(Draft::new(draft.as_str()), cx);
                                });
                            });
                        }
                        this.refresh_workspace(cx);
                    }
                    Err(error) => this.workspace_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_reference(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace.clone() else {
            return;
        };
        let Some(relative) = workspace.workspace_relative(path) else {
            self.workspace_error = Some(format!("{path} is outside the workspace"));
            cx.notify();
            return;
        };
        self.open_files_page();
        self.select_workspace_file(relative, cx);
    }

    fn file_mentions(text: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut at = 0;
        while let Some(mention) = next_mention(text, at, ReferenceKind::File) {
            out.push((mention.path.to_string(), mention.label.to_string()));
            at = mention.span.end;
        }
        out
    }

    fn toggle_sidebar(&mut self, _: &ToggleSidebar, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        self.sidebar_state.collapsed = !self.sidebar_open;
        cx.notify();
    }

    fn close_drawer(&mut self, _: &CloseDrawer, window: &mut Window, cx: &mut Context<Self>) {
        self.close_drawer_surface(window, cx);
    }

    fn close_drawer_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminal_shell_menu_open {
            self.close_terminal_shell_menu();
            cx.notify();
            return;
        }
        if self.settings_state.open {
            self.settings_state.close();
            cx.notify();
            return;
        }
        if self.sidebar_state.more_open {
            self.sidebar_state.more_open = false;
            window.focus(&self.sidebar_more_focus.anchor);
            cx.notify();
            return;
        }
        if SidebarPresentation::for_viewport(f32::from(window.viewport_size().width))
            == SidebarPresentation::Drawer
        {
            self.sidebar_open = false;
            self.sidebar_state.collapsed = true;
            cx.notify();
        }
    }

    fn start_workspace_session(&mut self, workspace_id: String, cx: &mut Context<Self>) {
        let (sessions, workspaces, terminals) = {
            let runtime = self.runtime.read(cx);
            (
                runtime.sessions.clone(),
                runtime.workspaces.clone(),
                runtime.terminals.clone(),
            )
        };
        let (Some(sessions), Some(workspaces), Some(terminals)) = (sessions, workspaces, terminals)
        else {
            return;
        };
        self.workspace_view_store
            .set_group_expanded(workspace_id.clone(), true);
        let runtime_entity = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let result =
                connect_workspace_session(sessions.clone(), workspaces, workspace_id, None).await;
            match result {
                Ok(hint) => {
                    let session_id = hint.session_id.clone();
                    let connected_workspace_id = hint.workspace_id.clone();
                    let _ = this.update(cx, |this, _cx| {
                        if this.pending_workspace_id.as_deref()
                            == Some(connected_workspace_id.as_str())
                        {
                            this.pending_workspace_id = None;
                        }
                    });
                    let _ = cx.update(|cx| {
                        install_session_runtime(
                            runtime_entity,
                            sessions,
                            terminals,
                            session_id,
                            Some(hint),
                            cx,
                        )
                    });
                }
                Err(error) => {
                    let _ = this.update(cx, |this, _cx| {
                        this.pending_workspace_id = None;
                    });
                    let _ = runtime_entity.update(cx, |runtime, cx| {
                        runtime.error = Some(error);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn reset_session(&mut self, cx: &mut Context<Self>) {
        self.sidebar_state.active_panel_id = None;
        self.start_session_with_options(None, None, cx);
    }

    fn start_creator_draft(&mut self, cx: &mut Context<Self>) {
        let prompt = entry_customization::creator_prompt(
            EntryRegion::Sidebar,
            cx.global::<Catalog>().locale(),
        );
        self.start_session_with_options(Some("cordis".to_owned()), Some(prompt.to_owned()), cx);
    }

    fn start_rightbar_creator_draft(&mut self, cx: &mut Context<Self>) {
        let prompt = entry_customization::creator_prompt(
            EntryRegion::Rightbar,
            cx.global::<Catalog>().locale(),
        );
        self.start_session_with_options(Some("cordis".to_owned()), Some(prompt.to_owned()), cx);
    }

    /// Shared workspace-session starter. `draft_prompt` models
    /// `startSession(undefined, { prompt, whenDraftExists: 'append' })`: the
    /// current text is retained and the localized Creator instructions are
    /// appended as new paragraphs after the target blank session is installed.
    fn start_session_with_options(
        &mut self,
        agent_preset: Option<String>,
        draft_prompt: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_state.active_panel_id = None;
        self.usage_open_turns.clear();
        self.usage_toggle_suppressions.clear();
        self.copied_turn = None;
        let previous_draft = if draft_prompt.is_some() {
            Some(self.composer_draft_text(cx))
        } else {
            None
        };
        self.composer_stats_open = ComposerStatsOpen::default();
        self.reset_session_with_preset(agent_preset, true, draft_prompt, previous_draft, cx);
    }

    /// Enter the self-referential authoring flow. When navigation will reuse
    /// the visible blank, stage `cordis` so the chip announces it; when that
    /// blank already carries another preset, session creation owns the new
    /// composition and the stage stays untouched, as in the oracle.
    fn start_creator_session(&mut self, cx: &mut Context<Self>) {
        let main_blank = self
            .sync_agent_preset_current_session(cx)
            .filter(|session| session.blank);
        let stage_for_reused_blank = main_blank.as_ref().is_none_or(|session| {
            session
                .agent_preset
                .as_deref()
                .is_none_or(|preset| preset == "cordis")
        });
        if stage_for_reused_blank {
            self.agent_preset_seat_controller.stage("cordis", true);
        }
        self.reset_session_with_preset(Some("cordis".to_owned()), false, None, None, cx);
    }

    fn reset_session_with_preset(
        &mut self,
        agent_preset: Option<String>,
        clear_previous_draft: bool,
        draft_prompt: Option<String>,
        previous_draft: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if clear_previous_draft {
            self.composer_placeholder_mode = ComposerPlaceholderMode::Hero;
            self.composer.update(cx, |bar, cx| {
                bar.editor().update(cx, |input, cx| {
                    input.set_draft(Draft::new(""), cx);
                });
            });
        }
        let (sessions, workspaces, active_session, terminals) = {
            let runtime = self.runtime.read(cx);
            (
                runtime.sessions.clone(),
                runtime.workspaces.clone(),
                runtime.active_session_id.clone(),
                runtime.terminals.clone(),
            )
        };
        let (Some(sessions), Some(workspaces), Some(terminals)) = (sessions, workspaces, terminals)
        else {
            return;
        };
        let runtime_entity = self.runtime.clone();
        let composer_entity = self.composer.clone();
        cx.spawn(async move |_, cx| {
            let target = {
                let workspace_snapshot = workspaces.snapshot();
                let session_list = sessions.list_snapshot();
                active_session
                    .as_ref()
                    .and_then(|session| {
                        workspace_location_for_session(&workspace_snapshot, &session_list, session)
                    })
                    .map(|(workspace_id, _)| workspace_id)
                    .or_else(|| recent_workspace_id(&workspace_snapshot.items, &session_list))
            };
            let mut target = target;
            if target.is_none() {
                let workspace_snapshot = workspaces.snapshot();
                let session_list = sessions.list_snapshot();
                if workspace_snapshot.items.is_empty() && session_list.ids.is_empty() {
                    if let workspace_api::RemoteResult::Ok(Some(value)) =
                        workspaces.initialize_default(None).await
                    {
                        target = Some(value.workspace.workspace_id);
                    }
                }
            }
            let Some(target) = target else {
                let _ = runtime_entity.update(cx, |runtime, cx| {
                    runtime.error = Some("no workspace is available for a new session".into());
                    cx.notify();
                });
                return;
            };
            let result =
                connect_workspace_session(sessions.clone(), workspaces, target, agent_preset).await;
            match result {
                Ok(hint) => {
                    let session_id = hint.session_id.clone();
                    let _ = cx.update(|cx| {
                        install_session_runtime(
                            runtime_entity,
                            sessions,
                            terminals,
                            session_id,
                            Some(hint),
                            cx,
                        )
                    });
                    if let Some(prompt) = draft_prompt {
                        let mut draft = previous_draft.unwrap_or_default();
                        if !draft.is_empty() {
                            draft.push('\n');
                        }
                        draft.push_str(&prompt);
                        let _ = composer_entity.update(cx, |bar, cx| {
                            bar.editor().update(cx, |input, cx| {
                                input.set_draft(Draft::new(&draft), cx);
                            });
                        });
                    }
                }
                Err(error) => {
                    let _ = runtime_entity.update(cx, |runtime, cx| {
                        runtime.error = Some(error);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn close_workspace_picker(&mut self, cx: &mut Context<Self>) {
        self.workspace_picker_open = false;
        self.workspace_picker = None;
        self.workspace_picker_subscription = None;
        cx.notify();
    }

    fn workspace_choice_projection(&self, cx: &App) -> (Vec<WorkspaceChoice>, Option<String>) {
        let runtime = self.runtime.read(cx);
        let workspaces = runtime.workspaces.as_ref().map(|model| model.snapshot());
        let sessions = runtime.sessions.as_ref().map(|model| model.list_snapshot());
        let active = runtime.active_session_id.clone();
        let active_hint = runtime.active_workspace_hint.clone();
        let located = workspaces.as_ref().and_then(|snapshot| {
            sessions.as_ref().and_then(|list| {
                active.as_ref().and_then(|session| {
                    workspace_location_for_session(snapshot, list, session)
                        .map(|(workspace_id, _)| workspace_id)
                })
            })
        });
        let selected = workspace_picker_selection(
            self.pending_workspace_id.as_deref(),
            located,
            active_hint.as_ref().map(|hint| hint.workspace_id.as_str()),
        );
        let choices = workspaces
            .map(|snapshot| {
                snapshot
                    .items
                    .iter()
                    .map(|workspace| WorkspaceChoice {
                        id: workspace.workspace_id.clone(),
                        title: workspace.title.clone(),
                        path: workspace.path.clone(),
                        selected: selected.as_deref() == Some(workspace.workspace_id.as_str()),
                    })
                    .collect()
            })
            .unwrap_or_default();
        (choices, selected)
    }

    fn toggle_workspace_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace_picker_open {
            self.close_workspace_picker(cx);
            return;
        }
        let (choices, selected) = self.workspace_choice_projection(cx);
        let picker = cx
            .new(|cx| WorkspacePicker::new(choices, selected.as_deref(), true, false, window, cx));
        let subscription = cx.subscribe(&picker, |this, _, event, cx| {
            match event {
                WorkspacePickerEvent::Pick(workspace_id) => {
                    let workspace_id = workspace_id.clone();
                    this.pending_workspace_id = Some(workspace_id.clone());
                    this.close_workspace_picker(cx);
                    this.start_workspace_session(workspace_id, cx);
                }
                WorkspacePickerEvent::AddWorkspace => {
                    this.close_workspace_picker(cx);
                    this.add_workspace(cx);
                }
                WorkspacePickerEvent::Dismiss => this.close_workspace_picker(cx),
            }
            cx.notify();
        });
        self.workspace_picker = Some(picker);
        self.workspace_picker_subscription = Some(subscription);
        self.workspace_picker_open = true;
        cx.notify();
    }

    fn add_workspace(&mut self, cx: &mut Context<Self>) {
        if self.workspace_action_busy {
            return;
        }
        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
            return;
        };
        self.workspace_action_busy = true;
        let picker = self.directory_picker.clone();
        cx.spawn(async move |this, cx| {
            let picked = picker.pick(cx.clone()).await;
            let outcome = match picked {
                Ok(Some(path)) => {
                    match workspaces
                        .create(workspace_api::WorkspaceCreateRequest { path })
                        .await
                    {
                        workspace_api::RemoteResult::Ok(value) => Ok(value.workspace.workspace_id),
                        workspace_api::RemoteResult::Err(error) => {
                            Err(format!("{}: {}", error.code, error.message))
                        }
                    }
                }
                Ok(None) => Ok(String::new()),
                Err(error) => Err(error),
            };
            let _ = this.update(cx, |this, cx| {
                this.workspace_action_busy = false;
                match outcome {
                    Ok(workspace_id) if !workspace_id.is_empty() => {
                        this.start_workspace_session(workspace_id, cx);
                    }
                    Ok(_) => {}
                    Err(error) => {
                        this.show_workspace_message(error, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sync_workspace_sessions(&mut self, cx: &mut Context<Self>) {
        let (active_session_id, active_workspace_hint, sessions, workspaces_model) = {
            let runtime = self.runtime.read(cx);
            (
                runtime.active_session_id.clone(),
                runtime.active_workspace_hint.clone(),
                runtime.sessions.clone(),
                runtime.workspaces.clone(),
            )
        };
        let Some(sessions) = sessions else {
            return;
        };
        if let Some(workspaces) = workspaces_model.as_ref() {
            self.ensure_workspace_invalidation_pump(&sessions, workspaces, cx);
        }
        let api_list = sessions.list_snapshot();
        let workspace_snapshot = workspaces_model.as_ref().map(|model| model.snapshot());
        let mut snapshot = project_browser_snapshot(
            &api_list,
            workspace_snapshot.as_ref(),
            &self.workspace_view_store,
            sessions.search_result_limit,
            self.workspace_search_request,
        );
        snapshot.wide = self.sidebar_open && !self.sidebar_state.collapsed;
        snapshot.panel_active = self.sidebar_state.active_panel_id.is_some();
        snapshot.list = ui_session_list(&api_list, active_session_id.as_ref());
        snapshot.statuses = snapshot
            .list
            .by_id
            .iter()
            .map(|(id, summary)| {
                (
                    id.clone(),
                    ui_workspace_model::SessionStatus {
                        running: summary.running,
                        ..ui_workspace_model::SessionStatus::default()
                    },
                )
            })
            .collect();
        if snapshot != self.workspace_snapshot {
            let workspaces = snapshot.workspaces.clone();
            self.workspace_snapshot = snapshot;
            self.workspace_dialogs
                .update(cx, |dialog, cx| dialog.set_workspaces(workspaces, cx));
            self.publish_workspace_snapshot(cx);
        }
        self.rebind_file_workspace(
            workspace_snapshot.as_ref(),
            &api_list,
            active_session_id.as_ref(),
            active_workspace_hint.as_ref(),
            cx,
        );
        if self.workspace_picker_open
            && let Some(picker) = self.workspace_picker.clone()
        {
            let (choices, _) = self.workspace_choice_projection(cx);
            picker.update(cx, |picker, cx| picker.replace_choices(choices, cx));
        }
    }

    fn invalidate_file_workspace(&mut self, cx: &mut Context<Self>) {
        self.file_workspace_generation = self.file_workspace_generation.wrapping_add(1);
        self.scan_generation = self.scan_generation.wrapping_add(1);
        self.document_generation = self.document_generation.wrapping_add(1);
        self.search_generation = self.search_generation.wrapping_add(1);
        self.scan_pending = false;
        self.pending_search = None;
        self.pending_document_load = false;
        self.base_entries = Vec::new();
        self.loaded_dirs.clear();
        self.files_query = String::new();
        self.selected_file = None;
        self.operation = None;
        self.active_preview_id = None;
        self.preview_tab = TextTabState::default();
        self.preview_zoom = ZoomPreference::default();
        self.workspace_truncated = false;
        self.workspace_status = None;
        self.files_navigator.update(cx, |view, cx| {
            view.controller.replace_entries(Vec::new());
            view.controller.set_query("");
            view.controller.clear_selection();
            cx.notify();
        });
        self.update_document_snapshot(cx);
    }

    fn rebind_file_workspace(
        &mut self,
        workspace_snapshot: Option<&workspace_api::WorkspaceSnapshot>,
        sessions: &api::SessionListState,
        active_session_id: Option<&api::SessionId>,
        workspace_hint: Option<&WorkspaceSessionHint>,
        cx: &mut Context<Self>,
    ) {
        let target = file_workspace_target_with_hint(
            workspace_hint,
            workspace_snapshot,
            sessions,
            active_session_id,
        );
        let key = match &target {
            FileWorkspaceTarget::Manual => MANUAL_FILE_WORKSPACE_KEY.to_owned(),
            FileWorkspaceTarget::Rooted { key, .. } => key.clone(),
            FileWorkspaceTarget::Unresolved => UNRESOLVED_FILE_WORKSPACE_KEY.to_owned(),
        };
        if self.file_workspace_key.as_deref() == Some(key.as_str()) {
            return;
        }
        let binding = match target {
            FileWorkspaceTarget::Manual => Some(self.manual_workspace.clone()),
            FileWorkspaceTarget::Rooted { path, .. } => Some(WorkspaceBackend::for_root(&path)),
            FileWorkspaceTarget::Unresolved => None,
        };

        self.invalidate_file_workspace(cx);
        self.file_workspace_key = Some(key);
        match binding {
            Some(Ok(backend)) => {
                *self.open_path_cell.borrow_mut() = Some(backend.root().display().to_string());
                *self.session_open_path_cell.borrow_mut() =
                    Some(backend.root().display().to_string());
                self.workspace = Some(backend);
                self.workspace_error = None;
            }
            Some(Err(error)) => {
                *self.open_path_cell.borrow_mut() = None;
                *self.session_open_path_cell.borrow_mut() = None;
                self.workspace = None;
                self.workspace_error = Some(error);
            }
            None => {
                *self.open_path_cell.borrow_mut() = None;
                *self.session_open_path_cell.borrow_mut() = None;
                self.workspace = None;
                self.workspace_error = None;
            }
        }
        self.update_open_target(cx);
        self.sync_workspace_watch(cx);
        if self.workspace.is_some() {
            self.refresh_workspace(cx);
        }
        cx.notify();
    }

    fn publish_workspace_snapshot(&mut self, cx: &mut Context<Self>) {
        self.workspace_dirty = true;
        cx.notify();
    }

    /// Show one bounded Workspace notice. A newer gesture replaces the older
    /// string rather than accumulating toast history in the shell.
    fn show_workspace_message(&mut self, message: String, cx: &mut Context<Self>) {
        self.workspace_notice = Some(message);
        self.workspace_notice_generation = self.workspace_notice_generation.wrapping_add(1);
        let generation = self.workspace_notice_generation;
        self.workspace_notice_timer = Some(cx.spawn(async move |this, cx| {
            Timer::after(Duration::from_secs(4)).await;
            let _ = this.update(cx, |this, cx| {
                if this.workspace_notice_generation == generation {
                    this.workspace_notice = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn set_workspace_group_expanded(&mut self, key: &str, expanded: bool, cx: &mut Context<Self>) {
        self.workspace_view_store.set_group_expanded(key, expanded);
        self.publish_workspace_snapshot(cx);
    }

    /// Bridge Session-catalog and Workspace-model invalidations into window
    /// renders. Both models notify synchronously from whichever task commits
    /// the mutation, so the listeners only wake a coalescing pump that renders
    /// at most one frame per 50ms quantum. The registrations die with the
    /// app-lifetime models; the key tracks instance replacement across backend
    /// reconnects so a fresh pair re-arms the pump exactly once.
    fn ensure_workspace_invalidation_pump(
        &mut self,
        sessions: &Arc<ClientSessions>,
        workspaces: &Arc<ClientWorkspaceModel>,
        cx: &mut Context<Self>,
    ) {
        let key = Arc::as_ptr(workspaces) as usize;
        if self.workspace_invalidation_key == key {
            return;
        }
        self.workspace_invalidation_key = key;
        // Capacity-one coalescing channel: the receiver drains every queued
        // notification into one `cx.notify()`, so a notification already
        // pending makes further sends redundant. The bounded queue keeps
        // recurrent model callbacks from accumulating without a count limit.
        let (tx, mut rx) = tokio::sync::mpsc::channel::<()>(1);
        let session_tx = tx.clone();
        let sessions_unsubscriber = sessions.subscribe_list(Arc::new(move || {
            let _ = session_tx.try_send(());
        }));
        // The disposer only runs when called; dropping it keeps the
        // registration for the model's app lifetime.
        drop(sessions_unsubscriber);
        let workspace_unsubscriber = workspaces.subscribe(Arc::new(move || {
            let _ = tx.try_send(());
        }));
        drop(workspace_unsubscriber);
        cx.spawn(async move |entity, cx| {
            while rx.recv().await.is_some() {
                Timer::after(Duration::from_millis(50)).await;
                while rx.try_recv().is_ok() {}
                if entity.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    // ---- Workspace session row actions (WTB-004) ---------------------------

    fn show_workspace_notice(&mut self, notice: RowToast, cx: &mut Context<Self>) {
        self.workspace_toast_seq = self.workspace_toast_seq.wrapping_add(1);
        let state = notice.at_seq(self.workspace_toast_seq);
        let filter_visible =
            self.workspace_view_store.state().archived_filter != ArchivedFilter::Default;
        self.workspace_toast
            .update(cx, |toast, cx| toast.show(state, filter_visible, cx));
    }

    fn open_session_or_archived_notice(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let archived = self
            .runtime
            .read(cx)
            .workspaces
            .as_ref()
            .is_some_and(|workspaces| {
                workspaces
                    .snapshot()
                    .archived_session_ids
                    .iter()
                    .any(|id| id == session_id)
            });
        if archived {
            self.show_workspace_notice(RowToast::ArchivedNotOpenable, cx);
        } else {
            self.select_workspace_session(session_id, cx);
        }
    }

    fn pin_workspace_session(&mut self, session_id: &str, pinned: bool, cx: &mut Context<Self>) {
        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
            return;
        };
        let id = session_id.to_owned();
        cx.spawn(async move |this, cx| {
            let result = if pinned {
                workspaces.pin_session(id.clone()).await
            } else {
                workspaces.unpin_session(id.clone()).await
            };
            match result {
                workspace_api::RemoteResult::Ok(_) if pinned => {
                    let _ = this.update(cx, |this, cx| {
                        this.apply_pin_order(&id, cx);
                    });
                }
                workspace_api::RemoteResult::Ok(_) => {}
                workspace_api::RemoteResult::Err(error) => {
                    eprintln!(
                        "dsh-gpui: session pin toggle rejected: {}: {}",
                        error.code, error.message
                    );
                    let _ = this.update(cx, |this, cx| {
                        this.show_workspace_notice(
                            if pinned {
                                RowToast::PinFailed
                            } else {
                                RowToast::UnpinFailed
                            },
                            cx,
                        );
                    });
                }
            }
        })
        .detach();
    }

    fn apply_pin_order(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let runtime = self.runtime.read(cx);
        let (Some(sessions), Some(workspaces)) =
            (runtime.sessions.as_ref(), runtime.workspaces.as_ref())
        else {
            return;
        };
        let list = ui_session_list(&sessions.list_snapshot(), None);
        let workspace_snapshot = workspaces.snapshot();
        let workspace_views = ui_workspace_views(&workspace_snapshot);
        let row_state = dsh_client_ui_workspace::units::u163a::tree::SessionRowState {
            pinned_session_ids: workspace_snapshot.pinned_session_ids.clone(),
            archived_session_ids: workspace_snapshot.archived_session_ids.clone(),
            archived_filter: self.workspace_view_store.state().archived_filter,
        };
        let source = pin_order_source(&workspace_views, &list, row_state);
        let accounts = pin_order_accounts(&workspace_views, session_id);
        self.workspace_view_store
            .pin_session_order(session_id, &accounts, &source);
        self.publish_workspace_snapshot(cx);
    }

    fn archive_workspace_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let runtime = self.runtime.read(cx);
        let (Some(workspaces), Some(sessions)) =
            (runtime.workspaces.clone(), runtime.sessions.clone())
        else {
            return;
        };
        let id = session_id.to_owned();
        cx.spawn(async move |this, cx| {
            match workspaces.archive_session(id.clone(), false).await {
                workspace_api::RemoteResult::Ok(_) => {
                    let _ = this.update(cx, |this, cx| {
                        this.show_workspace_notice(
                            RowToast::Archived {
                                session_id: id.clone(),
                                message: None,
                                tone: None,
                            },
                            cx,
                        );
                    });
                }
                workspace_api::RemoteResult::Err(error) => {
                    if error.code == "workspace/session-active" {
                        let activity = error
                            .details
                            .get("activity")
                            .cloned()
                            .and_then(|value| {
                                serde_json::from_value::<Vec<workspace_api::SessionActivity>>(
                                    value,
                                )
                                .ok()
                            })
                            .unwrap_or_default()
                            .into_iter()
                            .map(|entry| {
                                dsh_client_ui_workspace::units::u163b::contract::SessionActivity {
                                    kind: entry.kind,
                                    items: entry
                                        .items
                                        .unwrap_or_default()
                                        .into_iter()
                                        .map(|item| {
                                            dsh_client_ui_workspace::units::u163b::contract::SessionActivityItem {
                                                id: item.id,
                                                label: item.label,
                                            }
                                        })
                                        .collect(),
                                }
                            })
                            .collect();
                        let list = sessions.list_snapshot();
                        let title = list
                            .by_id
                            .get(&api::SessionId::new(id.clone()))
                            .map(|summary| summary.display_title.clone())
                            .unwrap_or_else(|| id.clone());
                        let _ = this.update(cx, |this, cx| {
                            this.archive_confirm_dialog.update(cx, |dialog, cx| {
                                dialog.open(
                                    &SessionArchiveConfirmRequest {
                                        session_id: id.clone(),
                                        display_title: title,
                                        activity,
                                    },
                                    cx,
                                )
                            });
                        });
                    } else {
                        eprintln!(
                            "dsh-gpui: session archive rejected: {}: {}",
                            error.code, error.message
                        );
                    }
                }
            }
        })
        .detach();
    }

    fn stop_and_archive_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
            return;
        };
        let id = session_id.to_owned();
        cx.spawn(
            async move |this, cx| match workspaces.archive_session(id.clone(), true).await {
                workspace_api::RemoteResult::Ok(_) => {
                    let _ = this.update(cx, |this, cx| {
                        this.archive_confirm_dialog
                            .update(cx, |dialog, cx| dialog.hop_resolved(cx));
                        this.show_workspace_notice(
                            RowToast::StoppedAndArchived {
                                session_id: id.clone(),
                                message: None,
                                tone: None,
                            },
                            cx,
                        );
                    });
                }
                workspace_api::RemoteResult::Err(error) => {
                    let message = format!("{}: {}", error.code, error.message);
                    let _ = this.update(cx, |this, cx| {
                        this.archive_confirm_dialog
                            .update(cx, |dialog, cx| dialog.hop_rejected(message, cx));
                    });
                }
            },
        )
        .detach();
    }

    fn unarchive_workspace_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
            return;
        };
        let id = session_id.to_owned();
        cx.spawn(async move |_, _| {
            if let workspace_api::RemoteResult::Err(error) =
                workspaces.unarchive_session(id.clone()).await
            {
                eprintln!(
                    "dsh-gpui: session unarchive rejected: {}: {}",
                    error.code, error.message
                );
            }
        })
        .detach();
    }

    fn confirm_session_rename(&mut self, session_id: &str, title: &str, cx: &mut Context<Self>) {
        let Some(sessions) = self.runtime.read(cx).sessions.clone() else {
            return;
        };
        let id = api::SessionId::new(session_id);
        let title = title.to_owned();
        cx.spawn(async move |this, cx| {
            let result: Result<(), String> = async {
                if let Some(binding) = sessions.binding(&id) {
                    return match binding.session.rename(title.clone()).await {
                        api::RemoteResult::Ok(_) => Ok(()),
                        api::RemoteResult::Err(failure) => {
                            Err(format!("{}: {}", failure.code, failure.message))
                        }
                    };
                }
                let reference = sessions
                    .retain(
                        SessionTarget::Session(id.clone()),
                        "workspaceOperation",
                        vec![],
                        Some(false),
                        None,
                    )
                    .map_err(|error| error.to_string())?;
                let outcome = match reference.binding() {
                    Ok(binding) => match binding.session.rename(title.clone()).await {
                        api::RemoteResult::Ok(_) => Ok(()),
                        api::RemoteResult::Err(failure) => {
                            Err(format!("{}: {}", failure.code, failure.message))
                        }
                    },
                    Err(error) => Err(error.to_string()),
                };
                reference.release();
                outcome
            }
            .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => {
                    this.session_rename_dialog
                        .update(cx, |dialog, cx| dialog.hop_resolved(cx));
                }
                Err(message) => {
                    this.session_rename_dialog
                        .update(cx, |dialog, cx| dialog.hop_rejected(message, cx));
                }
            });
        })
        .detach();
    }

    fn fork_workspace_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        let runtime = self.runtime.read(cx);
        let (Some(sessions), Some(terminals)) =
            (runtime.sessions.clone(), runtime.terminals.clone())
        else {
            return;
        };
        let runtime_entity = self.runtime.clone();
        let id = api::SessionId::new(session_id);
        let source_id = session_id.to_owned();
        cx.spawn(async move |this, cx| {
            match sessions
                .fork(id.clone(), None, true, Some(false), None)
                .await
            {
                Ok(child_id) => {
                    let _ = cx.update(|cx| {
                        install_session_runtime(
                            runtime_entity,
                            sessions,
                            terminals,
                            child_id,
                            None,
                            cx,
                        )
                    });
                }
                Err(error) => {
                    if error.rpc_error.code == "session/migration-required" {
                        let _ = this.update(cx, |this, cx| {
                            this.show_workspace_notice(
                                RowToast::ForkRequiresOpen {
                                    session_id: source_id.clone(),
                                },
                                cx,
                            );
                        });
                    } else {
                        eprintln!(
                            "dsh-gpui: session fork rejected: {}: {}",
                            error.rpc_error.code, error.rpc_error.message
                        );
                    }
                }
            }
        })
        .detach();
    }

    fn insert_workspace_before(
        &mut self,
        workspace_id: String,
        anchor: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
            return;
        };
        cx.spawn(async move |_, _| {
            if let workspace_api::RemoteResult::Err(error) =
                workspaces.insert_before(workspace_id, anchor).await
            {
                eprintln!(
                    "dsh-gpui: workspace reorder rejected: {}: {}",
                    error.code, error.message
                );
            }
        })
        .detach();
    }

    fn search_workspace_sessions(&mut self, query: &str, cx: &mut Context<Self>) {
        let Some(sessions) = self.runtime.read(cx).sessions.clone() else {
            return;
        };
        if let Some(cancel) = self.workspace_search_cancel.take() {
            cancel.cancel();
        }
        let cancel = api::CancelToken::new();
        self.workspace_search_cancel = Some(cancel.clone());
        let query = query.to_owned();
        let browser = self.workspace_browser.clone();
        let handle = self.runtime_handle.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        handle.spawn(async move {
            let result = sessions.search(query.clone(), cancel).await;
            let _ = tx.send((query, result));
        });
        cx.spawn(async move |_, cx| {
            let Ok((query, result)) = rx.await else {
                return;
            };
            let _ = browser.update(cx, |browser, cx| match result {
                Ok(value) => browser.complete_remote_search(
                    &query,
                    ui_workspace_model::ContentSearchPage {
                        items: value
                            .items
                            .into_iter()
                            .map(|item| ui_workspace_model::SessionSearchResultItem {
                                session_id: item.session_id.to_string(),
                                snippet: item.snippet,
                            })
                            .collect(),
                        has_more: value.has_more,
                    },
                    cx,
                ),
                Err(_) => browser.fail_remote_search(&query, cx),
            });
        })
        .detach();
    }

    fn run_workspace_content_search(&mut self, query: String, cx: &mut Context<Self>) {
        let Some(sessions) = self.runtime.read(cx).sessions.clone() else {
            return;
        };
        let browser = self.workspace_browser.clone();
        cx.spawn(async move |_, cx| {
            let result = sessions
                .search(query.clone(), api::CancelToken::new())
                .await;
            let _ = browser.update(cx, |browser, cx| match result {
                api::RemoteResult::Ok(value) => {
                    browser.complete_remote_search(
                        &query,
                        ui_workspace_model::ContentSearchPage {
                            items: value
                                .items
                                .into_iter()
                                .map(|item| ui_workspace_model::SessionSearchResultItem {
                                    session_id: item.session_id.as_str().to_owned(),
                                    snippet: item.snippet,
                                })
                                .collect(),
                            has_more: value.has_more,
                        },
                        cx,
                    );
                }
                api::RemoteResult::Err(_) => browser.fail_remote_search(&query, cx),
            });
        })
        .detach();
    }

    fn handle_workspace_browser_event(
        &mut self,
        event: WorkspaceBrowserEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            WorkspaceBrowserEvent::OpenSession(session) => {
                self.select_workspace_session(&session, cx);
            }
            WorkspaceBrowserEvent::NotifyArchivedNotOpenable => {
                self.show_workspace_notice(RowToast::ArchivedNotOpenable, cx);
            }
            WorkspaceBrowserEvent::SetGroupExpanded { key, expanded } => {
                self.set_workspace_group_expanded(&key, expanded, cx);
            }
            WorkspaceBrowserEvent::SetSessionOrder { account_key, order } => {
                let initial = self
                    .workspace_view_store
                    .state()
                    .session_order_by_account
                    .clone();
                self.workspace_view_store
                    .set_session_order(account_key, order, &initial);
                self.publish_workspace_snapshot(cx);
            }
            WorkspaceBrowserEvent::InsertWorkspaceBefore {
                workspace_id,
                anchor,
            } => {
                self.insert_workspace_before(workspace_id, anchor, cx);
            }
            WorkspaceBrowserEvent::StartSession(workspace_id) => {
                self.start_workspace_session(workspace_id, cx);
            }
            WorkspaceBrowserEvent::RequestSearch => {
                self.workspace_search_request = self.workspace_search_request.wrapping_add(1);
                self.publish_workspace_snapshot(cx);
            }
            WorkspaceBrowserEvent::MarkSessionUnread { .. } => {
                // Read-state persistence is session-status seam work owned
                // elsewhere; the projection already derives unread display.
            }
            WorkspaceBrowserEvent::RequestAddWorkspace => self.add_workspace(cx),
            WorkspaceBrowserEvent::CloseAddWorkspace => {}
            WorkspaceBrowserEvent::ExpandSidebar => {
                self.sidebar_open = true;
                if self.sidebar_state.collapsed {
                    self.sidebar_state.toggle_collapsed();
                }
                cx.notify();
            }
            WorkspaceBrowserEvent::RemoteSearchRequested(query) => {
                self.run_workspace_content_search(query, cx);
            }
            WorkspaceBrowserEvent::UnarchiveSession(session_id) => {
                self.unarchive_workspace_session(&session_id, cx);
            }
            WorkspaceBrowserEvent::ArchiveSession(session_id) => {
                self.archive_workspace_session(&session_id, cx);
            }
            WorkspaceBrowserEvent::PinSession(session_id) => {
                self.pin_workspace_session(&session_id, true, cx);
            }
            WorkspaceBrowserEvent::UnpinSession(session_id) => {
                self.pin_workspace_session(&session_id, false, cx);
            }
            WorkspaceBrowserEvent::RenameWorkspaceRequest {
                workspace_id,
                display_title,
            } => {
                let stored_title = self
                    .workspace_snapshot
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.workspace_id == workspace_id)
                    .map(|workspace| workspace.title.clone())
                    .unwrap_or_else(|| display_title.clone());
                self.workspace_dialogs.update(cx, |dialog, cx| {
                    dialog.set_workspaces(self.workspace_snapshot.workspaces.clone(), cx);
                    dialog.open(
                        &WorkspaceActionRequest {
                            action: WorkspaceActionKind::Rename,
                            workspace_id,
                            display_title,
                            stored_title,
                        },
                        cx,
                    );
                });
            }
            WorkspaceBrowserEvent::DeleteWorkspaceRequest {
                workspace_id,
                display_title,
            } => {
                let stored_title = self
                    .workspace_snapshot
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.workspace_id == workspace_id)
                    .map(|workspace| workspace.title.clone())
                    .unwrap_or_else(|| display_title.clone());
                self.workspace_dialogs.update(cx, |dialog, cx| {
                    dialog.set_workspaces(self.workspace_snapshot.workspaces.clone(), cx);
                    dialog.open(
                        &WorkspaceActionRequest {
                            action: WorkspaceActionKind::Delete,
                            workspace_id,
                            display_title,
                            stored_title,
                        },
                        cx,
                    );
                });
            }
            WorkspaceBrowserEvent::RevealWorkspace { path, .. } => {
                let source = self.open_toast_source.clone();
                cx.spawn(async move |_, _| {
                    let outcome = open_target_path(&path, OpenTargetOperation::Reveal).await;
                    source.report(outcome);
                })
                .detach();
            }
            WorkspaceBrowserEvent::RenameSessionRequest {
                session_id,
                current_title,
            } => {
                self.session_rename_dialog.update(cx, |dialog, cx| {
                    dialog.open(
                        &SessionRenameTarget {
                            session_id,
                            current_title,
                        },
                        cx,
                    )
                });
            }
            WorkspaceBrowserEvent::SetGroupBy(mode) => {
                self.workspace_view_store.set_group_by(mode);
                self.publish_workspace_snapshot(cx);
            }
            WorkspaceBrowserEvent::SetOrderBy(mode) => {
                let initial = self
                    .workspace_view_store
                    .state()
                    .session_order_by_account
                    .clone();
                self.workspace_view_store.set_order_by(mode, &initial);
                self.publish_workspace_snapshot(cx);
            }
            WorkspaceBrowserEvent::SetArchivedFilter(filter) => {
                self.workspace_view_store.set_archived_filter(filter);
                self.publish_workspace_snapshot(cx);
            }
            WorkspaceBrowserEvent::RetainAccountKeys(keys) => {
                self.workspace_view_store.retain_account_keys(&keys);
            }
            WorkspaceBrowserEvent::SyncSessionOrders(orders) => {
                self.workspace_view_store.sync_session_orders(&orders);
            }
            WorkspaceBrowserEvent::CopySessionId(session_id) => {
                cx.write_to_clipboard(ClipboardItem::new_string(session_id));
                self.show_workspace_notice(RowToast::SessionIdCopied, cx);
            }
            WorkspaceBrowserEvent::ForkSession(session_id) => {
                self.fork_workspace_session(&session_id, cx);
            }
            // Disabled while the Host reading projection is unavailable; the menu
            // contract gates this action on `session_reading_ready`.
            WorkspaceBrowserEvent::MarkSessionUnread { .. } => {}
        }
    }

    fn set_workspace_order_by(&mut self, mode: SessionOrderBy, cx: &mut Context<Self>) {
        let initial_orders = active_browser_session_orders(&self.workspace_snapshot);
        self.workspace_view_store
            .set_order_by(mode, &initial_orders);
        self.sync_workspace_sessions(cx);
    }

    fn set_workspace_session_order(
        &mut self,
        account_key: &str,
        order: &[String],
        cx: &mut Context<Self>,
    ) {
        let initial_orders = active_browser_session_orders(&self.workspace_snapshot);
        self.workspace_view_store.set_session_order(
            account_key.to_owned(),
            order.to_vec(),
            &initial_orders,
        );
        self.sync_workspace_sessions(cx);
    }

    fn move_workspace(&mut self, workspace_id: &str, anchor: Option<&str>, cx: &mut Context<Self>) {
        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
            return;
        };
        let workspace_id = workspace_id.to_owned();
        let before_workspace_id = anchor.map(str::to_owned);
        self.runtime_handle.spawn(async move {
            if let workspace_api::RemoteResult::Err(error) = workspaces
                .insert_before(workspace_id, before_workspace_id)
                .await
            {
                eprintln!("workspace move failed: {}: {}", error.code, error.message);
            }
        });
    }

    fn confirm_workspace_rename(
        &mut self,
        workspace_id: &str,
        title: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
            return;
        };
        let workspace_id = workspace_id.to_owned();
        let title = title.to_owned();
        cx.spawn(async move |this, cx| {
            let result = workspaces.rename(workspace_id, title).await;
            let outcome = match result {
                workspace_api::RemoteResult::Ok(_) => Ok(()),
                workspace_api::RemoteResult::Err(error) => {
                    Err(format!("{}: {}", error.code, error.message))
                }
            };
            let _ = this.update(cx, |this, cx| match outcome {
                Ok(()) => this
                    .workspace_dialogs
                    .update(cx, |dialog, cx| dialog.rename_resolved(cx)),
                Err(message) => this
                    .workspace_dialogs
                    .update(cx, |dialog, cx| dialog.rename_rejected(message, cx)),
            });
        })
        .detach();
    }

    fn confirm_workspace_delete(&mut self, workspace_id: &str, cx: &mut Context<Self>) {
        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
            return;
        };
        let workspace_id = workspace_id.to_owned();
        cx.spawn(async move |this, cx| {
            let result = workspaces.delete(workspace_id).await;
            let outcome = match result {
                workspace_api::RemoteResult::Ok(_) => Ok(()),
                workspace_api::RemoteResult::Err(error) => {
                    Err(format!("{}: {}", error.code, error.message))
                }
            };
            let _ = this.update(cx, |this, cx| match outcome {
                Ok(()) => this
                    .workspace_dialogs
                    .update(cx, |dialog, cx| dialog.delete_committed(cx)),
                Err(message) => this
                    .workspace_dialogs
                    .update(cx, |dialog, cx| dialog.delete_rejected(message, cx)),
            });
        })
        .detach();
    }

    fn rename_workspace_session(
        &mut self,
        session_id: &str,
        current_title: &str,
        cx: &mut Context<Self>,
    ) {
        self.session_rename_dialog.update(cx, |dialog, cx| {
            dialog.open(
                &SessionRenameTarget {
                    session_id: session_id.to_owned(),
                    current_title: current_title.to_owned(),
                },
                cx,
            );
        });
    }

    fn select_workspace_session(&mut self, session: &str, cx: &mut Context<Self>) {
        self.composer_stats_open = ComposerStatsOpen::default();
        self.usage_open_turns.clear();
        self.usage_toggle_suppressions.clear();
        self.copied_turn = None;
        self.publish_workspace_snapshot(cx);
        let runtime_state = self.runtime.read(cx);
        let Some((sessions, terminals)) = runtime_state
            .sessions
            .clone()
            .zip(runtime_state.terminals.clone())
        else {
            return;
        };
        let runtime_entity = self.runtime.clone();
        let session_id = api::SessionId::new(session);
        cx.spawn(async move |_, cx| {
            let _ = cx.update(|cx| {
                install_session_runtime(runtime_entity, sessions, terminals, session_id, None, cx)
            });
        })
        .detach();
    }

    fn new_session(&mut self, _: &NewSession, _window: &mut Window, cx: &mut Context<Self>) {
        self.reset_session(cx);
        cx.notify();
    }

    fn branch_turn_at(
        &mut self,
        at_seq: u64,
        parent_message_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let (sessions, terminals, source_session_id) = {
            let runtime = self.runtime.read(cx);
            (
                runtime.sessions.clone(),
                runtime.terminals.clone(),
                runtime.active_session_id.clone(),
            )
        };
        let (Some(sessions), Some(terminals), Some(source_session_id)) =
            (sessions, terminals, source_session_id)
        else {
            self.runtime.update(cx, |runtime, cx| {
                runtime.error = Some("Session fork is unavailable until the host connects".into());
                cx.notify();
            });
            return;
        };
        let plan = fork_at_plan(
            source_session_id.as_str(),
            at_seq,
            parent_message_id.as_deref(),
        );
        let at_seq = i64::try_from(plan.at_seq).unwrap_or(i64::MAX);
        let shell_entity = cx.entity();
        let runtime_entity = self.runtime.clone();
        cx.spawn(async move |_, cx| {
            let result = sessions
                .fork(
                    source_session_id,
                    Some(at_seq),
                    plan.increase_title,
                    None,
                    None,
                )
                .await;
            match result {
                Ok(child_id) => {
                    let _ = shell_entity.update(cx, |this, cx| {
                        this.publish_workspace_snapshot(cx);
                        install_session_runtime(
                            runtime_entity.clone(),
                            sessions.clone(),
                            terminals.clone(),
                            child_id,
                            None,
                            cx,
                        );
                    });
                }
                Err(error) => {
                    let _ = runtime_entity.update(cx, |runtime, cx| {
                        runtime.error = Some(error.to_string());
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn release_composer_attachment_ids(&mut self, ids: &[String]) {
        if let Some(controller) = &self.composer_controller {
            for id in ids {
                controller.release_draft_attachment(id);
            }
            self.composer_uploads = controller.file_uploads().snapshot();
        }
        self.composer_attachment_ids
            .retain(|id| !ids.iter().any(|submitted| submitted == id));
        self.composer_attachment_projection_key.clear();
    }

    fn release_composer_attachments(&mut self) {
        if let Some(controller) = &self.composer_controller {
            for id in self.composer_attachment_ids.drain(..) {
                controller.release_draft_attachment(&id);
            }
        } else {
            self.composer_attachment_ids.clear();
        }
        self.composer_uploads.clear();
        self.composer_attachment_session = None;
        self.composer_attachments.clear();
        self.native_composer_attachment_session = None;
        self.composer_attachment_projection_key.clear();
    }

    fn ensure_remote_access_follow(&mut self, client: &remote::HostUnaryClient) {
        if self.remote_access_started {
            return;
        }
        self.remote_access_started = true;
        let (uplink_tx, uplink_rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
        self.remote_access_uplink = Some(uplink_tx);
        let client = client.clone();
        let events = self.host_events.clone();
        self.runtime_handle.spawn(async move {
            let mut frames = remote::open_mux_stream::<
                dsh_api_remote_access::units::u009a::RemoteAccessFrame,
                Value,
            >(
                client,
                "remoteAccess/follow",
                json!({}),
                dsh_api_terminal_controller::units::u004b::signal::CancelToken::new(),
                uplink_rx,
            );
            while let Some(result) = frames.recv().await {
                let result = result.and_then(|frame| {
                    serde_json::to_value(frame).map_err(|error| error.to_string())
                });
                if events
                    .send(HostEvent {
                        method: "remoteAccess/frame",
                        result,
                    })
                    .is_err()
                {
                    return;
                }
            }
            let _ = events.send(HostEvent {
                method: "remoteAccess/closed",
                result: Ok(Value::Null),
            });
        });
    }

    fn refresh_composer_access(&mut self) {
        let access = self.remote_access_state.global("fileUploads/upload").get();
        self.composer_upload_denied = !access;
    }

    fn ensure_composer_file_lifecycle(&mut self, cx: &mut Context<Self>) {
        let (client, session_id) = {
            let runtime = self.runtime.read(cx);
            match (&runtime.session_client, &runtime.active_session_id) {
                (Some(client), Some(session_id)) => {
                    (Some(client.clone()), Some(session_id.as_str().to_owned()))
                }
                _ => (None, None),
            }
        };
        let (Some(client), Some(session_id)) = (client, session_id) else {
            self.release_composer_attachments();
            return;
        };
        self.ensure_remote_access_follow(&client);
        self.refresh_composer_access();
        if self.composer_attachment_session.as_deref() != Some(session_id.as_str())
            && !self.composer_attachment_ids.is_empty()
        {
            self.release_composer_attachments();
        }
        if self.composer_controller.is_none() {
            let controller = ConversationController::new(
                dsh_client_ui_conversation::units::u119a::SnapshotStore::new(None),
                Some(Arc::new(GpuiFileUploadProvider::new(client))),
            );
            let tx = self.composer_upload_tx.clone();
            let subscription = controller.file_uploads().subscribe(move || {
                let _ = tx.send(());
            });
            self._composer_upload_subscription = Some(subscription);
            self.composer_controller = Some(controller);
        }
        if let Some(controller) = &self.composer_controller {
            self.composer_uploads = controller.file_uploads().snapshot();
        }
        self.composer_attachment_session = Some(session_id);
    }

    fn pump_composer_uploads(&mut self) {
        let mut changed = false;
        while self.composer_upload_rx.try_recv().is_ok() {
            changed = true;
        }
        if changed && let Some(controller) = &self.composer_controller {
            self.composer_uploads = controller.file_uploads().snapshot();
        }
    }

    fn composer_attachments(&self) -> Vec<ComposerAttachment> {
        self.composer_controller
            .as_ref()
            .map(|controller| controller.resolve_draft_attachments(&self.composer_attachment_ids))
            .unwrap_or_default()
    }

    fn current_composer_image_limits(
        &self,
        cx: &Context<Self>,
    ) -> Option<dsh_client_ui_conversation::units::u119c::input_bar::ImageAttachmentLimits> {
        self.runtime
            .read(cx)
            .session
            .as_ref()
            .and_then(|session| session.projections.get("imageLimits"))
            .and_then(|value| composer_image_limits(&value))
    }

    fn composer_is_continuable_subagent(&self, cx: &Context<Self>) -> bool {
        self.runtime
            .read(cx)
            .session
            .as_ref()
            .is_some_and(|session| {
                session
                    .snapshot()
                    .subagent
                    .as_ref()
                    .is_some_and(|address| address.mode == api::SubagentMode::Continuable)
            })
    }

    fn add_composer_draft_files(&mut self, files: Vec<DraftFile>, cx: &mut Context<Self>) {
        if files.is_empty() || self.composer_upload_denied {
            return;
        }
        self.ensure_composer_file_lifecycle(cx);
        let intake_files = files
            .iter()
            .map(
                |file| dsh_client_ui_conversation::units::u119c::input_bar::IntakeFile {
                    media_type: file.media_type.clone(),
                    bytes: file.bytes.len() as u64,
                    directory: false,
                },
            )
            .collect::<Vec<_>>();
        let existing_images = self.composer_attachments();
        let existing_image_count = existing_images
            .iter()
            .filter(|attachment| attachment.is_image())
            .count();
        let existing_image_bytes = existing_images
            .iter()
            .filter(|attachment| attachment.is_image())
            .map(|attachment| attachment.file().bytes.len() as u64)
            .sum::<u64>();
        let language = cx.global::<Catalog>().locale().code().to_owned();
        if let Some(message) = dsh_client_ui_conversation::units::u119c::input_bar::intake_rejection(
            &language,
            &intake_files,
            existing_image_count,
            existing_image_bytes,
            self.composer_is_continuable_subagent(cx),
            self.current_composer_image_limits(cx),
        ) {
            self.runtime.update(cx, |runtime, cx| {
                runtime.error = Some(message);
                cx.notify();
            });
            return;
        }
        let Some(session_id) = self.composer_attachment_session.clone() else {
            return;
        };
        let Some(controller) = self.composer_controller.clone() else {
            return;
        };
        let created = controller.create_drafts(&session_id, &files, true);
        for attachment in created {
            self.composer_attachment_ids
                .push(attachment.id().to_owned());
        }
        self.composer_uploads = controller.file_uploads().snapshot();
        cx.notify();
    }

    fn pick_composer_files(&mut self, cx: &mut Context<Self>) {
        self.ensure_composer_file_lifecycle(cx);
        if self.composer_upload_denied || self.composer_controller.is_none() {
            return;
        }
        let reply = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let picked = reply.await.ok().and_then(Result::ok).flatten();
            let Some(paths) = picked else { return };
            let files: Vec<DraftFile> = paths
                .into_iter()
                .filter(|path| path.is_file())
                .filter_map(|path| {
                    let bytes = std::fs::read(&path).ok()?;
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "file".to_owned());
                    let media_type = match path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .map(|extension| extension.to_ascii_lowercase())
                        .as_deref()
                    {
                        Some("png") => "image/png",
                        Some("jpg" | "jpeg") => "image/jpeg",
                        Some("webp") => "image/webp",
                        Some("gif") => "image/gif",
                        Some("txt" | "md" | "log" | "json" | "toml" | "yaml" | "yml") => {
                            "text/plain"
                        }
                        Some("pdf") => "application/pdf",
                        _ => "application/octet-stream",
                    };
                    Some(DraftFile::new(name, media_type, bytes))
                })
                .collect();
            let _ = this.update(cx, |this, cx| this.add_composer_draft_files(files, cx));
        })
        .detach();
    }

    fn remove_composer_attachment(&mut self, id: &str, cx: &mut Context<Self>) {
        if self
            .composer_attachment_ids
            .iter()
            .any(|candidate| candidate == id)
        {
            if let Some(controller) = &self.composer_controller {
                controller.release_draft_attachment(id);
            }
            self.composer_attachment_ids
                .retain(|candidate| candidate != id);
            self.composer_uploads.remove(id);
            self.composer_attachment_projection_key.clear();
            cx.notify();
        } else {
            self.remove_native_composer_attachment(id, cx);
        }
    }

    fn retry_composer_upload(&mut self, id: &str, cx: &mut Context<Self>) {
        if self
            .composer_attachment_ids
            .iter()
            .any(|candidate| candidate == id)
        {
            let (Some(session_id), Some(controller)) = (
                self.composer_attachment_session.clone(),
                self.composer_controller.clone(),
            ) else {
                return;
            };
            controller.retry_file_upload(&session_id, id);
            self.composer_uploads = controller.file_uploads().snapshot();
            self.composer_attachment_projection_key.clear();
            cx.notify();
        } else {
            self.retry_native_composer_attachment(id, cx);
        }
    }

    fn ensure_command_catalog(&mut self, cx: &mut Context<Self>) {
        let (client, session_id) = {
            let runtime = self.runtime.read(cx);
            match (&runtime.session_client, &runtime.active_session_id) {
                (Some(client), Some(session_id)) => (client.clone(), session_id.clone()),
                _ => return,
            }
        };
        let key = session_id.as_str().to_owned();
        if self.command_catalog.contains_key(&key) || self.command_catalog_loading.contains(&key) {
            return;
        }
        self.command_catalog_loading.insert(key.clone());
        cx.spawn(async move |this, cx| {
            let result = client
                .unary_args::<Vec<NativeCommandDescriptor>>(
                    "commands/list",
                    json!({ "agentId": session_id }),
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                this.command_catalog_loading.remove(&key);
                match result {
                    Ok(commands) => {
                        this.command_catalog.insert(key, commands);
                    }
                    Err(error) => {
                        this.command_catalog.insert(key, Vec::new());
                        this.runtime.update(cx, |runtime, cx| {
                            runtime.error = Some(error.to_string());
                            cx.notify();
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ensure_skill_catalog(&mut self, cx: &mut Context<Self>) {
        let (client, session_id) = {
            let runtime = self.runtime.read(cx);
            match (&runtime.session_client, &runtime.active_session_id) {
                (Some(client), Some(session_id)) => (client.clone(), session_id.clone()),
                _ => return,
            }
        };
        let key = session_id.as_str().to_owned();
        if self.skill_catalog.contains_key(&key) || self.skill_catalog_loading.contains(&key) {
            return;
        }
        self.skill_catalog_loading.insert(key.clone());
        cx.spawn(async move |this, cx| {
            let result = client
                .unary_args::<NativeSkillCatalog>("skills/list", json!({ "sessionId": session_id }))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.skill_catalog_loading.remove(&key);
                this.skill_catalog.insert(
                    key,
                    result.map(|catalog| catalog.skills).unwrap_or_default(),
                );
                cx.notify();
            });
        })
        .detach();
    }

    fn replace_composer_span(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
        cx: &mut Context<Self>,
    ) {
        let mut draft = self.composer_draft_text(cx);
        if start > end
            || end > draft.len()
            || !draft.is_char_boundary(start)
            || !draft.is_char_boundary(end)
        {
            return;
        }
        draft.replace_range(start..end, replacement);
        let caret = start + replacement.len();
        self.composer.update(cx, |bar, cx| {
            bar.editor().update(cx, |input, cx| {
                let mut next = Draft::new(&draft);
                next.select_to(caret, false);
                input.set_draft(next, cx);
            });
        });
    }

    fn adjudicate_composer_space(&mut self, draft: &str, cx: &mut Context<Self>) {
        if self.composer_claim.is_some() || !draft.ends_with(' ') || draft.contains('\n') {
            return;
        }
        let Some(token) = draft.strip_suffix(' ') else {
            return;
        };
        let Some(name) = token.strip_prefix('/') else {
            return;
        };
        if name.is_empty() || name.chars().any(char::is_whitespace) {
            return;
        }
        let Some(session_id) = self.runtime.read(cx).active_session_id.clone() else {
            return;
        };
        let claim = self
            .command_catalog
            .get(session_id.as_str())
            .and_then(|commands| {
                commands
                    .iter()
                    .find(|command| command.name == name && command.input.is_some())
            })
            .cloned();
        if let Some(claim) = claim {
            self.composer_claim = Some(claim);
        }
    }

    fn sync_composer_claim(&mut self, draft: &str, cx: &mut Context<Self>) {
        let valid = self.composer_claim.as_ref().is_some_and(|claim| {
            claim.input.is_some()
                && (draft == format!("/{} ", claim.name)
                    || draft.starts_with(&format!("/{} ", claim.name)))
        });
        if self.composer_claim.is_some() && !valid {
            self.composer_claim = None;
        }
        if self.composer_claim.is_none() {
            let Some(session_id) = self.runtime.read(cx).active_session_id.clone() else {
                return;
            };
            let key = session_id.as_str();
            self.composer_claim = self
                .command_catalog
                .get(key)
                .and_then(|commands| {
                    commands.iter().find(|command| {
                        command.input.is_some()
                            && native_command_token_spellings(command)
                                .iter()
                                .any(|spelling| {
                                    draft == format!("/{spelling} ")
                                        || draft.starts_with(&format!("/{spelling} "))
                                })
                    })
                })
                .cloned();
        }
    }

    fn execute_claimed_command(&mut self, line: String, cx: &mut Context<Self>) -> bool {
        let trimmed = line.trim();
        if !trimmed.starts_with('/') {
            return false;
        }
        let separator = trimmed.find(char::is_whitespace);
        let token = separator.map_or(trimmed, |index| &trimmed[..index]);
        let typed_name = &token[1..];
        if typed_name.is_empty() {
            return false;
        }
        let (client, session_id, claim) = {
            let runtime = self.runtime.read(cx);
            let Some(session_id) = runtime.active_session_id.clone() else {
                return false;
            };
            let Some(claim) = runtime.session_client.as_ref().and_then(|client| {
                self.command_catalog
                    .get(session_id.as_str())
                    .and_then(|commands| resolve_native_command(typed_name, commands))
                    .cloned()
                    .map(|claim| (client.clone(), claim))
            }) else {
                return false;
            };
            (claim.0, session_id, claim.1)
        };
        if claim.input.is_none() {
            return false;
        }
        let accepts_attachments = claim.input.as_ref().is_some_and(|input| input.attachments);
        if !accepts_attachments && !self.composer_attachment_ids.is_empty() {
            let text = cx
                .t(ns::CONVERSATION, "command.attachmentsUnsupported")
                .to_string();
            self.runtime.update(cx, |runtime, cx| {
                runtime.error = Some(text);
                cx.notify();
            });
            return true;
        }
        let args = separator
            .map(|index| trimmed[index..].trim_start())
            .unwrap_or("");
        let line = if args.is_empty() {
            format!("/{} ", claim.name)
        } else {
            format!("/{} {}", claim.name, args)
        };
        let submitted_draft = trimmed.to_owned();
        let attachment_ids = self.composer_attachment_ids.clone();
        let submitted_attachment_ids = attachment_ids.clone();
        let controller = self.composer_controller.clone();
        cx.spawn(async move |this, cx| {
            let serialized = if attachment_ids.is_empty() {
                Ok(Vec::new())
            } else if let Some(controller) = controller {
                controller
                    .serialize_draft_attachments(&attachment_ids)
                    .await
                    .map(|result| {
                        result
                            .attachments
                            .into_iter()
                            .map(|attachment| {
                                serde_json::to_value(attachment).unwrap_or(Value::Null)
                            })
                            .collect::<Vec<_>>()
                    })
            } else {
                Err(
                    "conversation.serializeDraftAttachments: attachment store is unavailable"
                        .to_owned(),
                )
            };
            let outcome = match serialized {
                Ok(attachments) => client
                    .unary_args::<Option<Value>>(
                        "commands/execute",
                        json!({
                            "agentId": session_id,
                            "line": line.clone(),
                            "submittedAttachments": attachments,
                        }),
                    )
                    .await
                    .map_err(|error| error.to_string())
                    .and_then(|value| {
                        let Some(value) = value else {
                            return Err(format!("unknown or malformed command: {line}"));
                        };
                        if value
                            .get("result")
                            .and_then(|result| result.get("kind"))
                            .and_then(Value::as_str)
                            == Some("error")
                            && !submitted_attachment_ids.is_empty()
                        {
                            Err(value
                                .get("result")
                                .and_then(|result| result.get("text"))
                                .and_then(Value::as_str)
                                .unwrap_or("Command failed")
                                .to_owned())
                        } else {
                            Ok(())
                        }
                    }),
                Err(error) => Err(error),
            };
            let _ = this.update(cx, |this, cx| {
                match outcome {
                    Ok(()) => {
                        if this.composer_draft_text(cx).trim() == submitted_draft {
                            this.composer.update(cx, |bar, cx| {
                                bar.editor().update(cx, |input, cx| {
                                    input.set_draft(Draft::new(""), cx);
                                });
                            });
                        }
                        this.release_composer_attachment_ids(&submitted_attachment_ids);
                        this.composer_claim = None;
                    }
                    Err(error) => {
                        this.runtime.update(cx, |runtime, cx| {
                            runtime.error = Some(error);
                            cx.notify();
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    fn execute_command_line(&mut self, line: String, clear_draft: bool, cx: &mut Context<Self>) {
        let Some(session) = self.runtime.read(cx).session.clone() else {
            return;
        };
        if clear_draft {
            self.composer.update(cx, |bar, cx| {
                bar.editor().update(cx, |input, cx| {
                    input.set_draft(Draft::new(""), cx);
                });
            });
        }
        let runtime_entity = self.runtime.clone();
        cx.spawn(async move |_, cx| {
            if let Err(error) = session.command(line).await {
                let _ = runtime_entity.update(cx, |runtime, cx| {
                    runtime.error = Some(error.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn handle_command_menu_key(&mut self, key: &str, cx: &mut Context<Self>) {
        let reference_menu = self.reference_menu.borrow().clone();
        if let Some(menu) = reference_menu {
            match key {
                "escape" | "tabBack" => {
                    self.reference_menu_dismissed =
                        Some((menu.hit.span.start, menu.hit.query.clone()));
                    self.reference_menu.replace(None);
                    self.reference_menu_highlight = 0;
                    cx.notify();
                }
                _ if menu.rows.is_empty() => {}
                "up" | "down" => {
                    let len = menu.rows.len();
                    let current = self.reference_menu_highlight.min(len - 1);
                    self.reference_menu_highlight = if key == "up" {
                        (current + len - 1) % len
                    } else {
                        (current + 1) % len
                    };
                    cx.notify();
                }
                "enter" | "tab" => {
                    let index = self.reference_menu_highlight.min(menu.rows.len() - 1);
                    let row = menu.rows[index].clone();
                    self.pick_reference_candidate(
                        row.clone(),
                        menu.hit.clone(),
                        key == "tab" && row.drill,
                        cx,
                    );
                }
                _ => {}
            }
            return;
        }
        let candidates = self.command_menu_candidates.borrow().clone();
        if candidates.is_empty() {
            return;
        }
        match key {
            "up" | "down" => {
                let len = candidates.len();
                let current = self.command_menu_highlight.min(len - 1);
                self.command_menu_highlight = if key == "up" {
                    (current + len - 1) % len
                } else {
                    (current + 1) % len
                };
                cx.notify();
            }
            "enter" | "tab" => {
                let index = self.command_menu_highlight.min(candidates.len() - 1);
                let (command, hit) = candidates[index].clone();
                self.pick_command_candidate(command, hit, cx);
                self.command_menu_highlight = 0;
            }
            "escape" | "tabBack" => {
                let index = self.command_menu_highlight.min(candidates.len() - 1);
                let hit = candidates[index].1.clone();
                self.command_menu_dismissed = Some((hit.span.start, hit.query));
                self.command_menu_highlight = 0;
                cx.notify();
            }
            _ => {}
        }
    }

    fn pick_command_candidate(
        &mut self,
        command: NativeCommandDescriptor,
        hit: dsh_client_ui_input_trigger::units::u141b::TriggerHit,
        cx: &mut Context<Self>,
    ) {
        if command.name == "file" {
            self.replace_composer_span(hit.span.start, hit.span.end, "", cx);
            self.pick_composer_files(cx);
        } else if command.input.is_some() {
            let shown = if matches!(
                command.name.as_str(),
                "goal" | "plan" | "feedback" | "compact" | "permission" | "export"
            ) {
                cx.t("command", &format!("token.{}", command.name))
                    .to_string()
            } else {
                command.name.clone()
            };
            self.replace_composer_span(hit.span.start, hit.span.end, &format!("/{shown} "), cx);
        } else {
            self.replace_composer_span(hit.span.start, hit.span.end, "", cx);
            self.composer_claim = None;
            self.execute_command_line(format!("/{}", command.name), false, cx);
        }
    }

    fn ensure_reference_menu(
        &mut self,
        hit: &dsh_client_ui_input_trigger::units::u141b::TriggerHit,
        cx: &mut Context<Self>,
    ) {
        if hit.trigger != dsh_client_ui_input_trigger::units::u141b::TriggerChar::At {
            if self.reference_menu.borrow().is_some() {
                self.reference_menu.replace(None);
                self.reference_menu_highlight = 0;
            }
            return;
        }
        if self
            .reference_menu_dismissed
            .as_ref()
            .is_some_and(|(start, query)| *start == hit.span.start && hit.query.starts_with(query))
        {
            self.reference_menu.replace(None);
            return;
        }
        if self
            .reference_menu
            .borrow()
            .as_ref()
            .is_some_and(|menu| menu.hit == *hit)
        {
            return;
        }
        let (client, session_id) = {
            let runtime = self.runtime.read(cx);
            match (&runtime.session_client, &runtime.active_session_id) {
                (Some(client), Some(session_id)) => (client.clone(), session_id.clone()),
                _ => {
                    self.reference_menu.replace(None);
                    return;
                }
            }
        };
        self.reference_menu_generation += 1;
        let generation = self.reference_menu_generation;
        self.reference_menu_highlight = 0;
        let drilled = self
            .reference_menu_drilled
            .as_ref()
            .is_some_and(|(start, mention)| {
                *start == hit.span.start
                    && mention
                        .strip_prefix("@\"")
                        .or_else(|| mention.strip_prefix('@'))
                        .unwrap_or(mention)
                        == hit.query
            });
        self.reference_menu.replace(Some(NativeReferenceMenu {
            hit: hit.clone(),
            generation,
            loading: true,
            drilled,
            rows: Vec::new(),
        }));
        let locale = cx.global::<Catalog>().locale();
        let session_key = session_id.as_str().to_owned();
        let summaries = self
            .runtime
            .read(cx)
            .sessions
            .as_ref()
            .map(|sessions| sessions.list_snapshot().by_id)
            .unwrap_or_default()
            .into_iter()
            .map(|(id, row)| {
                (
                    id.as_str().to_owned(),
                    (
                        row.parent_id.map(|parent| parent.as_str().to_owned()),
                        row.origin,
                        row.updated_at,
                    ),
                )
            })
            .collect::<HashMap<_, _>>();
        let reference_menu = self.reference_menu.clone();
        let hit = hit.clone();
        cx.spawn(async move |this, cx| {
            let query = hit.query.clone();
            let files = client
                .unary_args::<Vec<NativeFileReferenceCandidate>>(
                    "fileReferences/list",
                    json!({ "agentId": session_id.clone(), "query": query.clone() }),
                )
                .await;
            let sessions = if hit.quoted {
                Ok(Vec::new())
            } else {
                client
                    .unary_args::<Vec<NativeSessionReferenceCandidate>>(
                        "sessionReferenceResolver/candidates",
                        json!({ "agentId": session_id, "query": query }),
                    )
                    .await
            };
            let _ = this.update(cx, move |_this, cx| {
                let current = reference_menu.borrow().as_ref().map(|menu| menu.generation);
                if current != Some(generation) {
                    return;
                }
                let translator = ReferenceTranslator::new(locale);
                let with_location =
                    crumbs_for(&hit.query, hit.quoted, drilled, &translator).is_none();
                let mut rows = Vec::new();
                if let Ok(files) = files {
                    for file in files {
                        rows.extend(file_candidate(
                            &FileCandidateInput {
                                path: &file.path,
                                kind: file.kind,
                            },
                            hit.quoted,
                            with_location,
                            &translator,
                        ));
                    }
                }
                if let Ok(candidates) = sessions {
                    let now = chrono::Utc::now().timestamp_millis();
                    let home = std::env::var("HOME").ok();
                    let mut children = Vec::new();
                    let mut ordinary = Vec::new();
                    for candidate in candidates {
                        let summary = summaries.get(&candidate.session_id);
                        let child = summary.is_some_and(|(_, origin, _)| {
                            *origin == Some(api::SessionOrigin::Subagent)
                        }) && summary.is_some_and(|(parent, _, _)| {
                            parent.as_deref() == Some(session_key.as_str())
                        });
                        let updated_at = summary
                            .map(|(_, _, updated_at)| *updated_at)
                            .unwrap_or(candidate.created_at);
                        let section = if child {
                            translator.t(
                                dsh_client_ui_reference::units::u147c::CopyKey::SectionSubagents,
                            )
                        } else {
                            translator
                                .t(dsh_client_ui_reference::units::u147c::CopyKey::SectionSessions)
                        };
                        let row = session_candidate(
                            &SessionCandidateInput {
                                mention: &candidate.mention,
                                cwd: candidate.cwd.as_deref(),
                                same_workspace: candidate.same_workspace,
                            },
                            candidate
                                .display_title
                                .as_deref()
                                .unwrap_or(candidate.label.as_str()),
                            updated_at,
                            now,
                            home.as_deref(),
                            &section,
                            &translator,
                        );
                        if child {
                            children.push(row);
                        } else {
                            ordinary.push(row);
                        }
                    }
                    rows.extend(children);
                    rows.extend(ordinary);
                }
                rows.truncate(32);
                if rows.is_empty() {
                    reference_menu.replace(None);
                } else if let Some(menu) = reference_menu.borrow_mut().as_mut() {
                    menu.loading = false;
                    menu.rows = rows;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn pick_reference_candidate(
        &mut self,
        row: ReferenceCandidateRow,
        hit: dsh_client_ui_input_trigger::units::u141b::TriggerHit,
        drill: bool,
        cx: &mut Context<Self>,
    ) {
        let parsed = parse_candidate(Some(&row.value)).and_then(Result::ok);
        let Some(value) = parsed else { return };
        let replacement = match value {
            dsh_client_ui_reference::units::u147c::ReferenceCandidateValue::File {
                file_kind,
                mention,
                ..
            } if file_kind == ReferenceCandidateKind::Directory && drill => mention,
            dsh_client_ui_reference::units::u147c::ReferenceCandidateValue::File {
                mention,
                ..
            } => {
                let cwd = self
                    .runtime
                    .read(cx)
                    .active_session_id
                    .as_ref()
                    .and_then(|session_id| {
                        self.runtime
                            .read(cx)
                            .sessions
                            .as_ref()?
                            .list_snapshot()
                            .by_id
                            .get(session_id)
                            .and_then(|row| row.cwd.clone())
                    });
                let mention = absolute_mention(&mention, cwd.as_deref());
                let tail = self
                    .composer_draft_text(cx)
                    .get(hit.span.end..)
                    .and_then(|tail| tail.chars().next());
                if tail == Some(' ') {
                    mention
                } else {
                    format!("{mention} ")
                }
            }
            dsh_client_ui_reference::units::u147c::ReferenceCandidateValue::Session {
                mention,
                ..
            } => {
                let tail = self
                    .composer_draft_text(cx)
                    .get(hit.span.end..)
                    .and_then(|tail| tail.chars().next());
                if tail == Some(' ') {
                    mention
                } else {
                    format!("{mention} ")
                }
            }
        };
        self.replace_composer_span(hit.span.start, hit.span.end, &replacement, cx);
        if drill {
            self.reference_menu_drilled = Some((hit.span.start, replacement));
            self.reference_menu_highlight = 0;
        } else {
            self.reference_menu_drilled = None;
            self.reference_menu.replace(None);
            self.reference_menu_highlight = 0;
        }
        cx.notify();
    }

    fn reference_menu_overlay(
        &self,
        menu: NativeReferenceMenu,
        shell: Entity<Self>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let locale = cx.global::<Catalog>().locale();
        let mut list = div()
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_hidden()
            .max_h(px(400.0));
        if menu.loading && menu.rows.is_empty() {
            for width in [0.32_f32, 0.48] {
                list = list.child(
                    div().min_h(px(34.0)).px(px(8.0)).py(px(6.0)).child(
                        div()
                            .h(px(18.0))
                            .w(relative(width))
                            .rounded(px(radius::XS))
                            .bg(p.alias_bg_skeleton),
                    ),
                );
            }
        }
        let active_index = self.reference_menu_highlight;
        let mut last_section: Option<String> = None;
        for (row_index, row) in menu.rows.iter().cloned().enumerate() {
            if Some(&row.section) != last_section.as_ref() {
                let first = last_section.is_none();
                last_section = Some(row.section.clone());
                list = list.child(
                    div()
                        .flex_none()
                        .min_h(px(23.0))
                        .px(px(8.0))
                        .pt(px(5.0))
                        .pb(px(2.0))
                        .when(!first, |heading| heading.mt(px(3.0)))
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_tertiary)
                        .child(row.section.clone()),
                );
            }
            let row_shell = shell.clone();
            let row_hit = menu.hit.clone();
            let pick_row = row.clone();
            let drill_shell = shell.clone();
            let drill_hit = menu.hit.clone();
            let drill_row = row.clone();
            let glyph = match row.icon {
                ReferenceRowIcon::File => "browse-outline",
                ReferenceRowIcon::Folder => "folder-close",
                ReferenceRowIcon::Session => "session-outline",
            };
            list = list.child(
                div()
                    .id(SharedString::from(format!("reference-row-{row_index}")))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .w_full()
                    .min_h(px(34.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(p.alias_label_primary)
                    .when(row_index == active_index, |element| {
                        element.bg(p.alias_interactive_bg_hover)
                    })
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cx.stop_propagation();
                        let _ = row_shell.update(cx, |this, cx| {
                            this.pick_reference_candidate(
                                pick_row.clone(),
                                row_hit.clone(),
                                false,
                                cx,
                            );
                        });
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(px(14.0))
                            .text_color(p.alias_menu_icon)
                            .child(icon(glyph).size(14.0)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .max_w(relative(0.4))
                            .truncate()
                            .whitespace_nowrap()
                            .child(row.name.clone()),
                    )
                    .when_some(row.description.clone(), |element, description| {
                        element.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_right()
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .text_color(p.alias_label_tertiary)
                                .child(description),
                        )
                    })
                    .when(row.drill, |element| {
                        element.child(
                            div()
                                .id(SharedString::from(format!("reference-drill-{row_index}")))
                                .flex_none()
                                .size(px(18.0))
                                .rounded(px(radius::XS))
                                .items_center()
                                .justify_center()
                                .text_color(p.alias_menu_icon)
                                .hover(move |style| {
                                    style
                                        .bg(p.alias_interactive_bg_hover)
                                        .text_color(p.alias_label_primary)
                                })
                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                    cx.stop_propagation();
                                    let _ = drill_shell.update(cx, |this, cx| {
                                        this.pick_reference_candidate(
                                            drill_row.clone(),
                                            drill_hit.clone(),
                                            true,
                                            cx,
                                        );
                                    });
                                })
                                .child(icon("chevron-right-outline").size(12.0)),
                        )
                    }),
            );
        }
        let translator = ReferenceTranslator::new(locale);
        let breadcrumbs = crumbs_for(&menu.hit.query, menu.hit.quoted, menu.drilled, &translator)
            .map(|trail| {
                let mut children: Vec<AnyElement> = Vec::new();
                for (index, crumb) in trail.into_iter().enumerate() {
                    if index > 0 {
                        children.push(
                            div()
                                .flex_none()
                                .text_color(p.alias_menu_icon)
                                .child(icon("chevron-right-outline").size(10.0))
                                .into_any_element(),
                        );
                    }
                    let current = crumb.current;
                    let crumb_shell = shell.clone();
                    let crumb_hit = menu.hit.clone();
                    let row = ReferenceCandidateRow {
                        name: crumb.label.clone(),
                        description: None,
                        icon: ReferenceRowIcon::Folder,
                        section: String::new(),
                        value: crumb.value,
                        drill: true,
                    };
                    children.push(
                        div()
                            .id(SharedString::from(format!("reference-crumb-{index}")))
                            .flex_none()
                            .max_w(relative(0.4))
                            .truncate()
                            .whitespace_nowrap()
                            .px(px(5.0))
                            .py(px(2.0))
                            .rounded(px(radius::SM))
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(if current {
                                p.alias_label_primary
                            } else {
                                p.alias_label_tertiary
                            })
                            .when(!current, |element| {
                                element.cursor_pointer().hover(move |style| {
                                    style
                                        .bg(p.alias_interactive_bg_hover)
                                        .text_color(p.alias_label_primary)
                                })
                            })
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                cx.stop_propagation();
                                if current {
                                    return;
                                }
                                let _ = crumb_shell.update(cx, |this, cx| {
                                    this.pick_reference_candidate(
                                        row.clone(),
                                        crumb_hit.clone(),
                                        true,
                                        cx,
                                    );
                                });
                            })
                            .child(crumb.label)
                            .into_any_element(),
                    );
                }
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(px(2.0))
                    .px(px(3.0))
                    .pt(px(3.0))
                    .pb(px(5.0))
                    .mb(px(2.0))
                    .border_b(px(0.5))
                    .border_color(p.alias_border_l1)
                    .children(children)
                    .into_any_element()
            });
        div()
            .absolute()
            .bottom_full()
            .left_0()
            .right_0()
            .mb(px(4.0))
            .p(px(4.0))
            .rounded(px(radius::LG))
            .bg(p.specific_menu)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
            .when_some(breadcrumbs, |menu, breadcrumbs| menu.child(breadcrumbs))
            .child(list)
            .into_any_element()
    }

    fn command_menu_overlay(
        &self,
        hit: dsh_client_ui_input_trigger::units::u141b::TriggerHit,
        commands: Vec<NativeCommandDescriptor>,
        loading: bool,
        shell: Entity<Self>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let mut commands = commands;
        if hit.position == dsh_client_ui_input_trigger::units::u141b::TriggerPosition::Leading
            && !commands.iter().any(|command| command.name == "file")
        {
            commands.insert(
                0,
                NativeCommandDescriptor {
                    definition_id: None,
                    name: "file".to_owned(),
                    description: String::new(),
                    input: None,
                },
            );
        }
        let mut rows: Vec<(NativeCommandDescriptor, String, String, Option<String>)> = commands
            .into_iter()
            .filter(|command| {
                hit.position == dsh_client_ui_input_trigger::units::u141b::TriggerPosition::Leading
                    || command.input.is_none()
            })
            .map(|command| {
                let localized = matches!(
                    command.name.as_str(),
                    "goal" | "plan" | "feedback" | "compact" | "permission" | "export"
                );
                let label = if localized {
                    cx.t("command", &format!("label.{}", command.name))
                        .to_string()
                } else {
                    command.name.clone()
                };
                let description = if localized {
                    cx.t("command", &format!("description.{}", command.name))
                        .to_string()
                } else {
                    command.description.clone()
                };
                let section = if hit.query.is_empty() {
                    Some(
                        if matches!(command.name.as_str(), "goal" | "plan" | "feedback" | "file") {
                            cx.t("command", "section.add").to_string()
                        } else {
                            cx.t("command", "section.commands").to_string()
                        },
                    )
                } else {
                    None
                };
                (command, label, description, section)
            })
            .collect();
        if !hit.query.is_empty() {
            let index = dsh_util_text_search::units::u078a::TextSearchIndex::new(
                rows,
                |(command, label, _, _)| dsh_util_text_search::units::u078a::SearchKeys {
                    fuzzy: vec![Some(command.name.clone()), Some(label.clone())],
                    substring: Vec::new(),
                },
            );
            rows = index.search(&hit.query).into_iter().cloned().collect();
        }
        rows.sort_by_key(|(command, _, _, _)| {
            if hit.query.is_empty() {
                match command.name.as_str() {
                    "file" => 0,
                    "goal" => 1,
                    "plan" => 2,
                    "feedback" => 3,
                    "compact" => 10,
                    "permission" => 11,
                    "model" => 12,
                    "export" => 13,
                    _ => 20,
                }
            } else {
                0
            }
        });
        *self.command_menu_candidates.borrow_mut() = rows
            .iter()
            .map(|(command, _, _, _)| (command.clone(), hit.clone()))
            .collect();
        if self.command_menu_highlight >= rows.len() {
            // Rendering is immutable here; the next key/render normalizes this
            // value. Keeping the stored index monotonic mirrors the oracle's
            // clamped active row without mutating during layout.
        }
        let mut list = div()
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_hidden()
            .max_h(px(400.0));
        let mut last_section: Option<String> = None;
        if loading && rows.is_empty() {
            for width in [0.32_f32, 0.48] {
                list = list.child(
                    div().min_h(px(34.0)).px(px(8.0)).py(px(6.0)).child(
                        div()
                            .h(px(18.0))
                            .w(relative(width))
                            .rounded(px(radius::XS))
                            .bg(p.alias_bg_skeleton),
                    ),
                );
            }
        }
        let active_index = self.command_menu_highlight;
        for (row_index, (command, label, description, section)) in rows.into_iter().enumerate() {
            if section.is_some() && section != last_section {
                let first = last_section.is_none();
                last_section = section.clone();
                list = list.child(
                    div()
                        .flex_none()
                        .min_h(px(23.0))
                        .px(px(8.0))
                        .pt(px(5.0))
                        .pb(px(2.0))
                        .when(!first, |row| row.mt(px(3.0)))
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM)
                        .text_color(p.alias_label_tertiary)
                        .child(section.unwrap_or_default()),
                );
            }
            let row_command = command.clone();
            let row_hit = hit.clone();
            let row_shell = shell.clone();
            let name = command.name.clone();
            let alias = (!label.eq_ignore_ascii_case(&name)).then_some(name);
            let glyph = match command.name.as_str() {
                "goal" => Some("goal-outline"),
                "plan" => Some("plan-outline"),
                "feedback" => Some("paper-plane-outline"),
                "compact" => Some("compact-outline"),
                "permission" => Some("shield-outline"),
                "export" => Some("download-outline"),
                _ => None,
            };
            list = list.child(
                div()
                    .id(SharedString::from(format!(
                        "slash-command-{}",
                        command.name
                    )))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .w_full()
                    .min_h(px(34.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(p.alias_label_primary)
                    .when(row_index == active_index, |row| {
                        row.bg(p.alias_interactive_bg_hover)
                    })
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cx.stop_propagation();
                        let _ = row_shell.update(cx, |this, cx| {
                            this.pick_command_candidate(row_command.clone(), row_hit.clone(), cx);
                        });
                    })
                    .when_some(glyph, |row, glyph| {
                        row.child(
                            div()
                                .flex_none()
                                .size(px(14.0))
                                .text_color(p.alias_menu_icon)
                                .child(icon(glyph).size(14.0)),
                        )
                    })
                    .child(
                        div()
                            .flex_none()
                            .max_w(relative(0.4))
                            .truncate()
                            .whitespace_nowrap()
                            .child(label),
                    )
                    .when_some(alias, |row, alias| {
                        row.child(
                            div()
                                .flex_none()
                                .max_w(relative(0.2))
                                .truncate()
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .text_color(p.alias_label_tertiary)
                                .child(alias),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_right()
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_label_tertiary)
                            .child(description),
                    ),
            );
        }
        div()
            .absolute()
            .bottom_full()
            .left_0()
            .right_0()
            .mb(px(4.0))
            .p(px(4.0))
            .rounded(px(radius::LG))
            .bg(p.specific_menu)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
            .child(list)
            .into_any_element()
    }

    fn reconcile_composer_attachment_session(&mut self, cx: &mut Context<Self>) {
        let session = self
            .runtime
            .read(cx)
            .active_session_id
            .as_ref()
            .map(|session| session.as_str().to_owned());
        if self.native_composer_attachment_session == session {
            return;
        }
        self.native_composer_attachment_session = session;
        if !self.composer_attachments.is_empty() {
            self.composer_attachments.clear();
            self.sync_composer_attachment_view(cx);
        }
    }

    fn sync_composer_attachment_view(&mut self, _cx: &mut Context<Self>) {
        // Native shell attachments and ConversationController draft attachments share
        // one rail. The render path owns the combined projection; mutations only
        // invalidate its cache here.
        self.composer_attachment_projection_key.clear();
    }

    fn composer_image_limits(
        &self,
        cx: &App,
    ) -> Option<dsh_client_ui_conversation::units::u119c::ImageAttachmentLimits> {
        let projection = self
            .runtime
            .read(cx)
            .session
            .as_ref()?
            .projections
            .get("imageLimits")?;
        if projection
            .get("mediaTypes")
            .and_then(Value::as_array)
            .is_none()
        {
            return None;
        }
        Some(
            dsh_client_ui_conversation::units::u119c::ImageAttachmentLimits {
                media_types: &["image/png", "image/jpeg", "image/webp", "image/gif"],
                max_images_per_message: projection.get("maxImagesPerMessage")?.as_u64()? as usize,
                max_image_bytes: projection.get("maxImageBytes")?.as_u64()?,
                max_message_image_bytes: projection.get("maxMessageImageBytes")?.as_u64()?,
                max_image_dimension: projection.get("maxImageDimension")?.as_u64()? as u32,
            },
        )
    }

    fn intake_composer_paths(&mut self, paths: &[std::path::PathBuf], cx: &mut Context<Self>) {
        self.reconcile_composer_attachment_session(cx);
        let Some(session_id) = self
            .runtime
            .read(cx)
            .active_session_id
            .as_ref()
            .map(|session| session.as_str().to_owned())
        else {
            self.runtime.update(cx, |runtime, cx| {
                runtime.error = Some("File upload requires a connected session".to_owned());
                cx.notify();
            });
            return;
        };
        let Some(backend) = self.host_bridge.backend.clone() else {
            self.runtime.update(cx, |runtime, cx| {
                runtime.error = Some("File upload requires a connected Host".to_owned());
                cx.notify();
            });
            return;
        };
        let noncontinuable_child = self
            .runtime
            .read(cx)
            .session
            .as_ref()
            .and_then(|session| session.snapshot().subagent)
            .is_some_and(|address| address.mode != api::SubagentMode::Continuable);
        if noncontinuable_child {
            let text = cx.t(ns::CONVERSATION, "attachment.dropBlocked").to_string();
            self.runtime.update(cx, |runtime, cx| {
                runtime.error = Some(text);
                cx.notify();
            });
            return;
        }
        let files = paths
            .iter()
            .map(|path| {
                let media = composer_image_media_type(path);
                IntakeFile {
                    media_type: media
                        .map(|media| media.as_str().to_owned())
                        .unwrap_or_else(|| "application/octet-stream".to_owned()),
                    bytes: std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0),
                    directory: path.is_dir(),
                }
            })
            .collect::<Vec<_>>();
        let continuable_child = self
            .runtime
            .read(cx)
            .session
            .as_ref()
            .and_then(|session| session.snapshot().subagent)
            .is_some_and(|address| address.mode == api::SubagentMode::Continuable);
        let existing_images = self
            .composer_attachments
            .iter()
            .filter(|attachment| attachment.image)
            .collect::<Vec<_>>();
        if let Some(rejection) = intake_rejection(
            cx.global::<Catalog>().locale().code(),
            &files,
            existing_images.len(),
            existing_images
                .iter()
                .map(|attachment| attachment.bytes)
                .sum(),
            continuable_child,
            self.composer_image_limits(cx),
        ) {
            self.runtime.update(cx, |runtime, cx| {
                runtime.error = Some(rejection);
                cx.notify();
            });
            return;
        }
        let ordinary_session = self
            .runtime
            .read(cx)
            .session
            .as_ref()
            .is_some_and(|session| session.snapshot().subagent.is_none());
        for path in paths {
            if path.is_dir() {
                continue;
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("file")
                .to_owned();
            let bytes = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
            let media = composer_image_media_type(path);
            let id = uuid::Uuid::new_v4().to_string();
            let inline = media.is_some() && !ordinary_session;
            self.composer_attachments.push(NativeComposerAttachment {
                id: id.clone(),
                path: path.clone(),
                name: name.clone(),
                bytes,
                media_type: media.map(|media| media.as_str().to_owned()),
                image: media.is_some(),
                receipt_id: None,
                inline,
                uploading: !inline,
                progress: (!inline).then_some(0.0),
                failure: None,
            });
            if !inline {
                self.start_composer_attachment_upload(
                    id,
                    path.clone(),
                    name,
                    media,
                    session_id.clone(),
                    backend.clone(),
                );
            }
        }
        self.sync_composer_attachment_view(cx);
        cx.notify();
    }

    fn start_composer_attachment_upload(
        &self,
        id: String,
        path: std::path::PathBuf,
        name: String,
        media: Option<UploadImageMediaType>,
        session_id: String,
        backend: Arc<BackendController<ProcessBackend>>,
    ) {
        let events = self.host_events.clone();
        let progress_id = id.clone();
        let progress_events = events.clone();
        let progress: dsh_client_file_upload::units::u167a::client::ProgressCallback =
            Arc::new(move |progress| {
                let value = json!({
                    "id": progress_id,
                    "loaded": progress.loaded,
                    "total": progress.total,
                });
                let _ = progress_events.send(HostEvent {
                    method: "composer-attachment/progress",
                    result: Ok(value),
                });
            });
        self.host_bridge.runtime.spawn(async move {
            let result =
                upload_composer_path(backend, session_id, path, name, media, progress).await;
            let value = match result {
                Ok(receipt) => json!({
                    "id": id,
                    "receiptId": receipt.get("receiptId").cloned().unwrap_or(Value::Null),
                    "receipt": receipt,
                }),
                Err(error) => json!({ "id": id, "error": error }),
            };
            let _ = events.send(HostEvent {
                method: "composer-attachment/settled",
                result: Ok(value),
            });
        });
    }

    fn remove_native_composer_attachment(&mut self, id: &str, cx: &mut Context<Self>) {
        self.composer_attachments
            .retain(|attachment| attachment.id != id);
        self.sync_composer_attachment_view(cx);
        cx.notify();
    }

    fn retry_native_composer_attachment(&mut self, id: &str, cx: &mut Context<Self>) {
        self.reconcile_composer_attachment_session(cx);
        let Some(session_id) = self
            .runtime
            .read(cx)
            .active_session_id
            .as_ref()
            .map(|session| session.as_str().to_owned())
        else {
            return;
        };
        let Some(backend) = self.host_bridge.backend.clone() else {
            return;
        };
        let Some(index) = self
            .composer_attachments
            .iter()
            .position(|attachment| attachment.id == id)
        else {
            return;
        };
        let attachment = self.composer_attachments[index].clone();
        self.composer_attachments[index].uploading = true;
        self.composer_attachments[index].failure = None;
        self.composer_attachments[index].progress = Some(0.0);
        self.start_composer_attachment_upload(
            id.to_owned(),
            attachment.path,
            attachment.name,
            attachment
                .media_type
                .as_deref()
                .and_then(UploadImageMediaType::parse),
            session_id,
            backend,
        );
        self.sync_composer_attachment_view(cx);
        cx.notify();
    }

    fn clear_ready_composer_attachments(&mut self, cx: &mut Context<Self>) {
        let before = self.composer_attachments.len();
        self.composer_attachments
            .retain(|attachment| !attachment.ready());
        if self.composer_attachments.len() != before {
            self.sync_composer_attachment_view(cx);
        }
    }

    fn composer_uploads_pending(&self) -> bool {
        self.composer_attachments.iter().any(|attachment| {
            attachment.uploading
                || (!attachment.inline
                    && attachment.receipt_id.is_none()
                    && attachment.failure.is_some())
        })
    }

    fn composer_prompt_attachment_parts(&self) -> Vec<NativePromptAttachmentPart> {
        self.composer_attachments
            .iter()
            .filter(|attachment| attachment.ready())
            .map(|attachment| {
                if attachment.inline {
                    NativePromptAttachmentPart::InlineImage {
                        path: attachment.path.clone(),
                        media_type: attachment
                            .media_type
                            .clone()
                            .unwrap_or_else(|| "image/png".to_owned()),
                        name: Some(attachment.name.clone()),
                    }
                } else {
                    NativePromptAttachmentPart::Receipt(
                        attachment.receipt_id.clone().unwrap_or_default(),
                    )
                }
            })
            .collect()
    }

    fn composer_draft_text(&self, cx: &App) -> String {
        self.composer
            .read(cx)
            .editor()
            .read(cx)
            .draft()
            .text()
            .to_owned()
    }

    fn steer_composer_queue(&mut self, cx: &mut Context<Self>) {
        let (running, subagent, session, queued) = match self.runtime.read(cx).session.as_ref() {
            Some(session) => {
                let snapshot = session.snapshot();
                let queued = session
                    .projections
                    .get("inbox")
                    .map(|inbox| decode_inbox_projection(&inbox).next_turn)
                    .unwrap_or_default();
                (
                    snapshot.running,
                    snapshot.subagent,
                    Some(session.clone()),
                    queued,
                )
            }
            None => (false, None, None, Vec::new()),
        };
        let steering_available = composer_steering_available(subagent.as_ref());
        if !running || !steering_available || queued.is_empty() {
            return;
        }
        let Some(session) = session else { return };
        let runtime_entity = self.runtime.clone();
        let steer_failed_text = cx.t(ns::CONVERSATION, "queue.steerFailed").to_string();
        cx.spawn(async move |_, cx| {
            for item in queued {
                match session
                    .update_queue(api::MessageId::from(item.id), api::QueueAction::Steer)
                    .await
                {
                    Ok(_) => continue,
                    Err(error)
                        if error.code == "session/steer-unavailable"
                            || error.code == "session/queue-item-not-found" =>
                    {
                        return;
                    }
                    Err(_) => {
                        let _ = runtime_entity.update(cx, |runtime, cx| {
                            runtime.error = Some(steer_failed_text.clone());
                            cx.notify();
                        });
                        return;
                    }
                }
            }
        })
        .detach();
    }

    fn submit_composer(&mut self, accelerated: bool, cx: &mut Context<Self>) {
        let draft_text = self.composer_draft_text(cx);
        let (running, subagent) = match self.runtime.read(cx).session.as_ref() {
            Some(session) => {
                let snapshot = session.snapshot();
                (snapshot.running, snapshot.subagent)
            }
            None => (false, None),
        };
        let steering_available = composer_steering_available(subagent.as_ref());
        if accelerated && draft_text.trim().is_empty() {
            self.steer_composer_queue(cx);
            return;
        }
        let preferred = busy_enter_preference(self.setting("ui-conversation", "busyEnter"));
        let gesture = if accelerated {
            ComposerSubmitGesture::Accelerated
        } else {
            ComposerSubmitGesture::Enter
        };
        let input_mode = resolve_submit_mode(preferred, running, gesture, steering_available);
        self.submit_composer_admission(draft_text, input_mode, cx);
    }

    fn submit_composer_admission(
        &mut self,
        draft_text: String,
        input_mode: InputSubmitMode,
        cx: &mut Context<Self>,
    ) {
        if self.composer_submitting {
            return;
        }
        if self.composer_uploads_pending() {
            let text = cx.t(ns::CONVERSATION, "file.stillUploading").to_string();
            self.runtime.update(cx, |runtime, cx| {
                runtime.error = Some(text);
                cx.notify();
            });
            return;
        }
        let submitted_attachment_ids = self.composer_attachment_ids.clone();
        let attachment_parts = self.composer_prompt_attachment_parts();
        if composer_submission_body(&draft_text).is_none()
            && submitted_attachment_ids.is_empty()
            && attachment_parts.is_empty()
        {
            return;
        }
        let body = composer_submission_body(&draft_text).unwrap_or_default();
        self.pump_composer_uploads();
        let prepared = if let Some(controller) = &self.composer_controller {
            composer_prompt_parts(
                controller,
                &submitted_attachment_ids,
                &self.composer_uploads,
            )
        } else if submitted_attachment_ids.is_empty() {
            Ok((Vec::new(), Vec::new()))
        } else {
            Err("conversation.sendSession: attachment store is unavailable".to_owned())
        };
        let (content, mut echo_attachments) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                self.runtime.update(cx, |runtime, cx| {
                    runtime.error = Some(error);
                    cx.notify();
                });
                return;
            }
        };
        echo_attachments.extend(self.composer_attachments.iter().filter_map(|attachment| {
            attachment.ready().then(|| {
                if attachment.image {
                    api::PendingSubmissionAttachment::Image(api::session::PendingSubmissionImage {
                        preview_url: attachment.path.to_string_lossy().to_string(),
                        name: Some(attachment.name.clone()),
                        width: None,
                        height: None,
                    })
                } else {
                    api::PendingSubmissionAttachment::File(api::FileAttachmentRef {
                        id: attachment.receipt_id.clone().unwrap_or_default(),
                        name: Some(attachment.name.clone()),
                        media_type: attachment.media_type.clone(),
                        bytes: attachment.bytes,
                    })
                }
            })
        }));
        let prompt_mode = composer_prompt_mode(input_mode);
        let (accept_tx, mut accept_rx) = tokio::sync::mpsc::unbounded_channel();
        let on_accept: api::session::AcceptCallback = Arc::new(move || {
            let _ = accept_tx.send(());
        });
        let submission = self.runtime.update(cx, |runtime, _| {
            runtime.begin_text_submission(
                body,
                content,
                echo_attachments,
                prompt_mode,
                attachment_parts,
                Some(on_accept),
            )
        });
        let Some(submission) = submission else {
            cx.notify();
            return;
        };
        self.composer_submitting = true;
        self.composer_submit_gate.set(false);
        cx.notify();
        let runtime_entity = self.runtime.clone();
        let composer = self.composer.clone();
        let runtime_handle = self.runtime_handle.clone();
        cx.spawn(async move |this, cx| {
            let generation = submission.generation;
            let (done_tx, done_rx) = tokio::sync::oneshot::channel();
            runtime_handle.spawn(async move {
                let (completion_tx, completion_rx) =
                    tokio::sync::oneshot::channel::<api::RemoteResult<api::SessionPromptValue>>();
                tokio::spawn(async move {
                    let _ = completion_tx.send(submit_composer_prompt(&submission).await);
                });
                let outcome = tokio::select! {
                    completed = completion_rx => match completed {
                        Ok(result) => ComposerAdmission::Completed(result),
                        Err(_) => ComposerAdmission::TransportDropped,
                    },
                    accepted = accept_rx.recv() => match accepted {
                        Some(()) => ComposerAdmission::Accepted,
                        None => ComposerAdmission::AcceptChannelClosed,
                    },
                };
                let _ = done_tx.send(outcome);
            });
            let outcome = done_rx.await.unwrap_or(ComposerAdmission::TransportDropped);
            let mut admitted = matches!(&outcome, ComposerAdmission::Accepted);
            let mut failure = None;
            match &outcome {
                ComposerAdmission::Completed(result) => match result {
                    Ok(value) => admitted = value.accepted,
                    Err(error) => failure = Some(error.to_string()),
                },
                ComposerAdmission::AcceptChannelClosed => {
                    failure = Some("Host prompt admission closed before acceptance".to_owned());
                }
                ComposerAdmission::TransportDropped => {
                    failure = Some("Host prompt admission ended without a result".to_owned());
                }
                ComposerAdmission::Accepted => {}
            }
            if !admitted && failure.is_none() {
                failure = Some("Host prompt admission was not accepted".to_owned());
            }
            if let Some(message) = failure {
                let _ = runtime_entity.update(cx, |runtime, cx| {
                    if runtime.owns_session_generation(generation) {
                        runtime.error = Some(message);
                        cx.notify();
                    }
                });
            }
            let _ = this.update(cx, |this, cx| {
                this.composer_submitting = false;
                this.composer_submit_gate.set(true);
                if admitted && this.composer_draft_text(cx) == draft_text {
                    this.clear_ready_composer_attachments(cx);
                    this.composer_placeholder_mode = ComposerPlaceholderMode::Session;
                    composer.update(cx, |bar, cx| {
                        bar.editor().update(cx, |input, cx| {
                            input.set_draft(Draft::new(""), cx);
                        });
                    });
                }
                if admitted {
                    for id in &submitted_attachment_ids {
                        this.remove_composer_attachment(id, cx);
                    }
                    this.composer_claim = None;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn cancel_active_session(&mut self, generation: u64, cx: &mut Context<Self>) {
        let Some(session) = self.runtime.read(cx).session.clone() else {
            stop_trace("cancel dropped: no installed session");
            return;
        };
        if !self.runtime.read(cx).owns_session_generation(generation) {
            stop_trace(format!(
                "cancel dropped: stale generation={generation} current={}",
                self.runtime.read(cx).session_generation
            ));
            return;
        }
        stop_trace(format!("invoking session.cancel generation={generation}"));
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        self.runtime_handle.spawn(async move {
            let _ = done_tx.send(session.cancel().await);
        });
        let runtime_entity = self.runtime.clone();
        cx.spawn(async move |_, cx| {
            let outcome = done_rx.await;
            let _ = runtime_entity.update(cx, |runtime, cx| {
                if !runtime.owns_session_generation(generation) {
                    return;
                }
                let failure = match outcome {
                    Ok(Ok(value)) if value.accepted => None,
                    Ok(Ok(_)) => Some("Host did not accept turn cancellation".to_owned()),
                    Ok(Err(error)) => Some(error.to_string()),
                    Err(_) => Some("Host cancellation ended without a result".to_owned()),
                };
                if let Some(failure) = failure {
                    stop_trace(format!("session.cancel failed: {failure}"));
                    runtime.error = Some(failure);
                    cx.notify();
                } else {
                    stop_trace("session.cancel accepted");
                }
            });
        })
        .detach();
    }

    fn stop_composer(&mut self, cx: &mut Context<Self>) {
        let generation = self.runtime.read(cx).session_generation;
        stop_trace(format!(
            "composer Stop event received generation={generation}"
        ));
        self.cancel_active_session(generation, cx);
    }

    fn retry_composer_continuation(&mut self, _cx: &mut Context<Self>) {
        // Exact retry is owned by the input object model's empty submission path.
        // Until that shell is installed the native bar does not advertise retry
        // (`retry_available` remains false), so this event is unreachable.
    }

    fn toggle_composer_command_menu(&mut self, cx: &mut Context<Self>) {
        let draft = self.composer_draft_text(cx);
        if let Some(hit) = detect_trigger(
            &draft,
            draft.len(),
            TriggerGuard {
                tier: GuardTier::Plain,
            },
        ) {
            let key = (hit.span.start, hit.query.clone());
            if self.command_menu_dismissed.as_ref() == Some(&key) {
                self.command_menu_dismissed = None;
            } else {
                self.command_menu_dismissed = Some(key);
            }
            cx.notify();
            return;
        }
        let mut next = draft;
        if !next.is_empty() && !next.ends_with([' ', '\n']) {
            next.push(' ');
        }
        next.push('/');
        self.command_menu_dismissed = None;
        self.composer.update(cx, |bar, cx| {
            bar.editor().update(cx, |input, cx| {
                input.set_draft(Draft::new(&next), cx);
            });
        });
        cx.notify();
    }

    fn toggle_terminal(&mut self, _: &ToggleTerminal, _: &mut Window, cx: &mut Context<Self>) {
        self.terminal_sidebar.toggle_expanded();
        cx.notify();
    }

    fn new_terminal(&mut self, _: &NewTerminal, window: &mut Window, cx: &mut Context<Self>) {
        self.open_terminal(None, window, cx);
    }

    fn open_terminal(
        &mut self,
        shell_path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_terminal_session();
        let Some(service) = self.ensure_terminal_service(cx) else {
            self.terminal_error = Some("Host terminal controller is not connected".into());
            self.terminal_sidebar.layout.expanded = true;
            self.terminal_sidebar.hidden = false;
            cx.notify();
            return;
        };
        let guide_key = self
            .active_right_tab()
            .filter(|tab| tab.guide)
            .map(|tab| occurrence_key(&tab));
        let shell = shell_path.or_else(|| self.terminal_selected_shell.clone());
        if let Some(shell) = shell.as_deref() {
            service.select_shell(shell);
        }
        let content_id = uuid::Uuid::new_v4().to_string();
        let key = self.terminal_sidebar.open_content(
            "terminal",
            Some(format!("sidebar://terminal/{content_id}")),
            Some(content_id.clone()),
            None,
        );
        let session = self.terminal_sidebar.session_id.clone();
        let view = service.view(&session, &key, &content_id, None, shell);
        self.terminal_views
            .insert((session.clone(), key.clone()), Arc::clone(&view));
        self.terminal_presentations
            .entry((session, key.clone()))
            .or_default()
            .mount(&view);
        self.terminal_error = None;
        self.terminal_sidebar.layout.primary.active = Some(key.clone());
        if let Some(guide_key) = guide_key {
            self.terminal_sidebar.close(&guide_key);
            self.terminal_sidebar.layout.expanded = true;
            self.terminal_sidebar.hidden = false;
            self.terminal_sidebar.layout.primary.active = Some(key.clone());
        }
        self.sync_terminal_retention();
        self.ensure_terminal_watch();
        window.focus(&self.terminal_focus);
        cx.notify();
    }

    fn ensure_terminal_service(&mut self, cx: &mut Context<Self>) -> Option<Arc<ClientTerminals>> {
        if self.terminals.is_none() {
            self.terminals = self.runtime.read(cx).terminals.clone();
        }
        self.terminals.clone()
    }

    /// Start one menu-lifetime shell discovery. Like the oracle AbortSignal,
    /// dismissal invalidates late completion instead of publishing stale state.
    fn request_terminal_shells(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.ensure_terminal_service(cx) else {
            self.terminal_error = Some("Host terminal controller is not connected".into());
            self.terminal_shells_requested = false;
            return;
        };
        if let Some(cancellation) = self.terminal_shell_cancellation.take() {
            cancellation.abort("terminal shell menu superseded");
        }
        self.terminal_shells_generation = self.terminal_shells_generation.wrapping_add(1);
        let generation = self.terminal_shells_generation;
        let cancellation = TerminalCancelToken::new();
        self.terminal_shell_cancellation = Some(cancellation.clone());
        self.terminal_shells_requested = true;
        self.terminal_error = None;
        let session = self.terminal_sidebar.session_id.clone();
        let request_cancellation = cancellation.clone();
        cx.spawn(async move |entity, cx| {
            let result = service.launch_shells(&session, &request_cancellation).await;
            let _ = entity.update(cx, |this, cx| {
                if this.terminal_shells_generation != generation || cancellation.is_aborted() {
                    return;
                }
                match result {
                    Ok(choices) => {
                        this.terminal_shells = bounded_terminal_shells(choices.shells);
                        this.terminal_selected_shell = choices.selected_shell;
                        this.terminal_error = None;
                    }
                    Err(error) => {
                        this.terminal_error = Some(error);
                    }
                }
                this.terminal_shells_requested = false;
                this.terminal_shell_cancellation = None;
                cx.notify();
            });
        })
        .detach();
    }

    fn close_terminal_shell_menu(&mut self) {
        if !self.terminal_shell_menu_open {
            return;
        }
        self.terminal_shell_menu_open = false;
        if let Some(cancellation) = self.terminal_shell_cancellation.take() {
            cancellation.abort("terminal shell menu closed");
        }
        self.terminal_shells_generation = self.terminal_shells_generation.wrapping_add(1);
        self.terminal_shells_requested = false;
    }

    fn sync_terminal_session(&mut self) {
        let session = self.session_id.0.clone();
        if self.terminal_sidebar.session_id == session {
            return;
        }
        let previous = self.terminal_sidebar.session_id.clone();
        self.terminal_layouts
            .insert(previous, self.terminal_sidebar.layout.clone());
        self.terminal_sidebar.layout = self.terminal_layouts.remove(&session).unwrap_or_default();
        self.terminal_sidebar.session_id = session;
        self.terminal_sidebar.hidden = !self.terminal_sidebar.layout.expanded;
        self.sync_terminal_retention();
    }

    fn terminal_content_for_key(&self, key: &str) -> Option<String> {
        let panes = [&self.terminal_sidebar.layout.primary]
            .into_iter()
            .chain(self.terminal_sidebar.layout.secondary.iter())
            .chain(self.terminal_sidebar.layout.floating.values());
        for pane in panes {
            if let Some(tab) = pane.tabs.iter().find(|tab| occurrence_key(tab) == key) {
                return tab.content_key.clone();
            }
        }
        None
    }

    fn ensure_terminal_view(&mut self, key: &str) -> Option<Arc<TerminalView>> {
        let session = self.terminal_sidebar.session_id.clone();
        let cache_key = (session.clone(), key.to_owned());
        if let Some(view) = self.terminal_views.get(&cache_key) {
            return Some(Arc::clone(view));
        }
        let content_id = self.terminal_content_for_key(key)?;
        let service = self.terminals.clone()?;
        let view = service.view(&session, key, &content_id, None, None);
        self.terminal_views
            .insert(cache_key.clone(), Arc::clone(&view));
        self.terminal_presentations
            .entry(cache_key)
            .or_default()
            .mount(&view);
        Some(view)
    }

    fn select_terminal_tab(&mut self, key: &str) {
        if self
            .terminal_sidebar
            .layout
            .primary
            .tabs
            .iter()
            .any(|tab| occurrence_key(tab) == key)
        {
            self.terminal_sidebar.layout.primary.active = Some(key.into());
        } else if let Some(secondary) = &mut self.terminal_sidebar.layout.secondary
            && secondary.tabs.iter().any(|tab| occurrence_key(tab) == key)
        {
            secondary.active = Some(key.into());
        } else {
            for pane in self.terminal_sidebar.layout.floating.values_mut() {
                if pane.tabs.iter().any(|tab| occurrence_key(tab) == key) {
                    pane.active = Some(key.into());
                    break;
                }
            }
        }
        if self
            .right_tab(key)
            .is_some_and(|tab| tab.id == "terminal" || tab.page == "terminal")
        {
            let _ = self.ensure_terminal_view(key);
        }
    }

    fn close_terminal_tab(&mut self, key: &str) {
        let session = self.terminal_sidebar.session_id.clone();
        let kind = self.right_tab(key).map(|tab| tab.id);
        let content_id = self.terminal_content_for_key(key);
        if kind.as_deref() == Some("terminal")
            && let (Some(service), Some(content_id)) = (self.terminals.clone(), content_id)
        {
            service.close(&session, key, &content_id, None);
        }
        if kind.as_deref() == Some("browser") {
            self.browser_store.borrow_mut().forget(key);
        }
        self.browser_views.remove(key);
        if self.right_tab_menu.as_deref() == Some(key) {
            self.right_tab_menu = None;
        }
        if self
            .terminal_rename
            .as_ref()
            .is_some_and(|(rename_key, _, _)| rename_key == key)
        {
            self.terminal_rename = None;
        }
        if let Some(presentation) = self
            .terminal_presentations
            .get_mut(&(session.clone(), key.to_owned()))
        {
            presentation.unmount();
        }
        self.terminal_presentations
            .remove(&(session.clone(), key.to_owned()));
        self.terminal_views
            .remove(&(session.clone(), key.to_owned()));
        self.terminal_scrolls.remove(&(session, key.to_owned()));
        self.terminal_sidebar.close(key);
        self.sync_terminal_retention();
    }

    fn right_tab_closeable(&self, key: &str) -> bool {
        let Some(tab) = self.right_tab(key) else {
            return false;
        };
        if !(tab.guide || tab.id == "guide") {
            return true;
        }
        let docked_count = [&self.terminal_sidebar.layout.primary]
            .into_iter()
            .chain(self.terminal_sidebar.layout.secondary.iter())
            .map(|pane| pane.tabs.len())
            .sum::<usize>();
        docked_count != 1
    }

    fn right_tab(&self, key: &str) -> Option<SidebarTabState> {
        [&self.terminal_sidebar.layout.primary]
            .into_iter()
            .chain(self.terminal_sidebar.layout.secondary.iter())
            .chain(self.terminal_sidebar.layout.floating.values())
            .flat_map(|pane| pane.tabs.iter())
            .find(|tab| occurrence_key(tab) == key)
            .cloned()
    }

    fn active_right_tab(&self) -> Option<SidebarTabState> {
        let layout = &self.terminal_sidebar.layout;
        layout
            .primary
            .active
            .as_deref()
            .and_then(|key| self.right_tab(key))
            .or_else(|| {
                layout
                    .secondary
                    .as_ref()
                    .and_then(|pane| pane.active.as_deref())
                    .and_then(|key| self.right_tab(key))
            })
            .or_else(|| {
                layout
                    .floating
                    .values()
                    .filter_map(|pane| pane.active.as_deref())
                    .find_map(|key| self.right_tab(key))
            })
    }

    fn right_pane(&self, pane_id: &str) -> Option<SidebarPaneState> {
        if self.terminal_sidebar.layout.primary.id == pane_id {
            return Some(self.terminal_sidebar.layout.primary.clone());
        }
        if let Some(secondary) = &self.terminal_sidebar.layout.secondary
            && secondary.id == pane_id
        {
            return Some(secondary.clone());
        }
        self.terminal_sidebar.layout.floating.get(pane_id).cloned()
    }

    fn right_tab_in_pane(&self, pane: &SidebarPaneState) -> Option<SidebarTabState> {
        pane.active
            .as_deref()
            .and_then(|key| pane.tabs.iter().find(|tab| occurrence_key(tab) == key))
            .cloned()
    }

    fn terminal_for_key(&mut self, key: &str) -> Option<(String, Arc<TerminalView>)> {
        let tab = self.right_tab(key)?;
        if tab.id != "terminal" && tab.page != "terminal" {
            return None;
        }
        let view = self.ensure_terminal_view(key)?;
        Some((key.to_owned(), view))
    }

    fn active_terminal(&mut self) -> Option<(String, Arc<TerminalView>)> {
        let tab = self.active_right_tab()?;
        let key = occurrence_key(&tab);
        self.terminal_for_key(&key)
    }

    fn open_dock_page(&mut self, kind: &str, title: String) -> String {
        let existing = [&self.terminal_sidebar.layout.primary]
            .into_iter()
            .chain(self.terminal_sidebar.layout.secondary.iter())
            .chain(self.terminal_sidebar.layout.floating.values())
            .flat_map(|pane| pane.tabs.iter())
            .find(|tab| tab.id == kind)
            .map(occurrence_key);
        if let Some(key) = existing {
            self.select_terminal_tab(&key);
            self.terminal_sidebar.layout.expanded = true;
            self.terminal_sidebar.hidden = false;
            return key;
        }
        let guide_key = self
            .active_right_tab()
            .filter(|tab| tab.guide)
            .map(|tab| occurrence_key(&tab));
        let content = uuid::Uuid::new_v4().to_string();
        let key = self.terminal_sidebar.open_content(
            kind,
            Some(format!("sidebar://{kind}/{content}")),
            Some(content),
            Some(title),
        );
        if let Some(guide_key) = guide_key {
            self.terminal_sidebar.close(&guide_key);
            self.terminal_sidebar.layout.expanded = true;
            self.terminal_sidebar.hidden = false;
            self.terminal_sidebar.layout.primary.active = Some(key.clone());
        }
        key
    }

    fn open_files_page(&mut self) -> String {
        self.files_open = true;
        self.open_dock_page("files", "Files".into())
    }

    fn open_browser_page(&mut self) -> String {
        self.open_dock_page("browser", "Browser".into())
    }

    fn ensure_browser_view(&mut self, key: &str, cx: &mut Context<Self>) -> Entity<BrowserTabView> {
        if let Some(view) = self.browser_views.get(key) {
            return view.clone();
        }
        let initial = self.browser_store.borrow().by_tab.get(key).cloned();
        let controller = BrowserController::new(
            key,
            "https://app.deepseek.local",
            initial,
            self.browser_store.clone(),
        );
        let view = cx.new(|cx| BrowserTabView::new(controller, cx));
        self.browser_views.insert(key.to_owned(), view.clone());
        view
    }

    /// Begin the oracle's inline terminal-title editor. Dockkit owns the drag
    /// gesture, so the double-click itself neither starts a drag nor selects the tab twice.
    fn begin_terminal_rename(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, view)) = self.terminal_for_key(key) else {
            return;
        };
        let state = view.state.get_snapshot();
        let title = state
            .title
            .clone()
            .or_else(|| state.info.as_ref().map(|info| info.title.clone()))
            .or_else(|| self.right_tab(&key).and_then(|tab| tab.title))
            .unwrap_or_else(|| terminal_copy(cx, "title", &[]).to_string());
        self.terminal_rename = Some((key, title.clone(), title));
        self.right_tab_menu = None;
        window.focus(&self.terminal_rename_focus);
        cx.notify();
    }

    fn cancel_terminal_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminal_rename.take().is_some() {
            window.focus(&self.terminal_focus);
            cx.notify();
        }
    }

    fn commit_terminal_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, original, draft)) = self.terminal_rename.take() else {
            return;
        };
        if let Some(next) = rename_commit(&draft, &original)
            && let Some((_, view)) = self.terminal_for_key(&key)
        {
            let runtime = self.runtime_handle.clone();
            runtime.spawn(async move {
                let _ = view.rename(&next).await;
            });
        }
        window.focus(&self.terminal_focus);
        cx.notify();
    }

    fn terminal_rename_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        match key {
            "enter" => self.commit_terminal_rename(window, cx),
            "escape" => self.cancel_terminal_rename(window, cx),
            "backspace" => {
                if let Some((_, _, draft)) = &mut self.terminal_rename {
                    draft.pop();
                }
                cx.notify();
            }
            _ if (event.keystroke.modifiers.platform || event.keystroke.modifiers.control)
                && key.eq_ignore_ascii_case("v") =>
            {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
                    && let Some((_, _, draft)) = &mut self.terminal_rename
                {
                    for ch in text.chars() {
                        if draft.chars().count() < 120 {
                            draft.push(ch);
                        }
                    }
                }
                cx.notify();
            }
            _ if event.keystroke.modifiers.platform || event.keystroke.modifiers.control => {}
            _ => {
                if let Some(text) = event.keystroke.key_char.as_deref()
                    && let Some((_, _, draft)) = &mut self.terminal_rename
                {
                    for ch in text.chars() {
                        if draft.chars().count() < 120 && !ch.is_control() {
                            draft.push(ch);
                        }
                    }
                    cx.notify();
                }
            }
        }
        cx.stop_propagation();
    }

    fn write_terminal_input(&mut self, data: &str, typed: bool, cx: &mut Context<Self>) {
        let Some((_, view)) = self.active_terminal() else {
            return;
        };
        view.write(data, typed);
        cx.notify();
    }

    fn terminal_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let paste =
            (ks.modifiers.platform || ks.modifiers.control) && ks.key.eq_ignore_ascii_case("v");
        if paste {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                self.write_terminal_input(&text, true, cx);
            }
            cx.stop_propagation();
            return;
        }
        if ks.modifiers.platform || ks.modifiers.alt {
            return;
        }
        let data = if ks.modifiers.control && ks.key.len() == 1 {
            let byte = ks.key.as_bytes()[0].to_ascii_lowercase();
            match byte {
                b'a'..=b'z' => Some(char::from(byte - b'a' + 1).to_string()),
                b'[' => Some("\x1b".into()),
                b'\\' => Some("\x1c".into()),
                b']' => Some("\x1d".into()),
                _ => None,
            }
        } else {
            match ks.key.as_str() {
                "enter" => Some("\r".into()),
                "backspace" => Some("\x7f".into()),
                "tab" => Some("\t".into()),
                "escape" => Some("\x1b".into()),
                "up" => Some("\x1b[A".into()),
                "down" => Some("\x1b[B".into()),
                "right" => Some("\x1b[C".into()),
                "left" => Some("\x1b[D".into()),
                "home" => Some("\x1b[H".into()),
                "end" => Some("\x1b[F".into()),
                "pageup" => Some("\x1b[5~".into()),
                "pagedown" => Some("\x1b[6~".into()),
                "delete" => Some("\x1b[3~".into()),
                _ => ks.key_char.clone(),
            }
        };
        let Some(data) = data else {
            return;
        };
        let typed = dsh_client_ui_sidebar_terminal::units::u168c::is_typed_input(&data, 0);
        self.write_terminal_input(&data, typed, cx);
        cx.stop_propagation();
    }

    fn close_key_in_layout(layout: &mut SidebarRightLayout, key: &str) -> bool {
        let mut closed = close_tab(&mut layout.primary, key).is_some();
        if let Some(secondary) = &mut layout.secondary {
            closed |= close_tab(secondary, key).is_some();
        }
        let floating: Vec<_> = layout.floating.keys().cloned().collect();
        for id in floating {
            if let Some(pane) = layout.floating.get_mut(&id) {
                closed |= close_tab(pane, key).is_some();
                if pane.tabs.is_empty() {
                    layout.floating.remove(&id);
                }
            }
        }
        if closed {
            layout.revision += 1;
        }
        closed
    }

    fn terminal_layout_mut(&mut self, session: &str) -> &mut SidebarRightLayout {
        if self.terminal_sidebar.session_id == session {
            &mut self.terminal_sidebar.layout
        } else {
            self.terminal_layouts
                .entry(session.to_owned())
                .or_insert_with(SidebarRightLayout::default)
        }
    }

    fn apply_terminal_roster(&mut self, session: String, terminals: Vec<WebTerminalInfo>) {
        let Some(service) = self.terminals.clone() else {
            return;
        };
        let listed: BTreeSet<String> = terminals.iter().map(|info| info.id.clone()).collect();
        let controlled: BTreeSet<String> = terminals
            .iter()
            .filter(|info| {
                info.origin == HostTerminalParty::Agent && info.control == HostTerminalParty::Agent
            })
            .map(|info| info.id.clone())
            .collect();
        let ended: BTreeSet<String> = self
            .terminal_agent_controlled
            .get(&session)
            .cloned()
            .unwrap_or_default()
            .difference(&listed)
            .cloned()
            .collect();
        self.terminal_agent_controlled
            .insert(session.clone(), controlled);

        if !ended.is_empty() {
            let mut closing = Vec::new();
            {
                let layout = self.terminal_layout_mut(&session);
                let panes = [&layout.primary]
                    .into_iter()
                    .chain(layout.secondary.iter())
                    .chain(layout.floating.values());
                for pane in panes {
                    for tab in &pane.tabs {
                        if tab.page != "terminal" {
                            continue;
                        }
                        let bound = tab
                            .content_key
                            .as_deref()
                            .and_then(|content| service.bound_terminal(&session, content));
                        if bound.is_some_and(|id| ended.contains(&id)) {
                            closing.push(occurrence_key(tab));
                        }
                    }
                }
            }
            for key in closing {
                let layout = self.terminal_layout_mut(&session);
                Self::close_key_in_layout(layout, &key);
                self.terminal_views.remove(&(session.clone(), key.clone()));
                self.terminal_presentations
                    .remove(&(session.clone(), key.clone()));
                self.terminal_scrolls
                    .remove(&(session.clone(), key.clone()));
            }
        }

        for info in terminals {
            if info.origin != HostTerminalParty::Agent
                || info.state != HostTerminalProcessState::Running
                || service.is_represented(&session, &info.id)
            {
                continue;
            }
            let content_id = uuid::Uuid::new_v4().to_string();
            let mut tab = SidebarTabState::new(
                "terminal",
                "terminal",
                Some(format!("sidebar://terminal/{content_id}")),
            );
            tab.content_key = Some(content_id.clone());
            let key = {
                let layout = self.terminal_layout_mut(&session);
                let key = open_tab(&mut layout.primary, tab);
                layout.expanded = true;
                layout.revision += 1;
                key
            };
            service.bind(&session, &content_id, &info.id);
            if self.terminal_sidebar.session_id == session {
                self.terminal_sidebar.hidden = false;
                let _ = self.ensure_terminal_view(&key);
            }
        }
        self.sync_terminal_retention();
    }

    fn ensure_terminal_watch(&mut self) {
        let Some(service) = self.terminals.clone() else {
            return;
        };
        let session = self.terminal_sidebar.session_id.clone();
        self.terminal_watches
            .retain(|watched, _| watched == &session);
        if self.terminal_watches.contains_key(&session) {
            return;
        }
        let sender = self.terminal_roster_sender.clone();
        let watched = session.clone();
        let listener: dsh_api_terminal_controller::units::u004c::roster::TerminalRosterListener =
            Arc::new(move |terminals| {
                let _ = sender.send((watched.clone(), terminals.to_vec()));
            });
        let watch = service.watch(&session, listener);
        self.terminal_watches.insert(session, watch);
    }

    fn sync_terminal_retention(&self) {
        let Some(service) = self.terminals.clone() else {
            return;
        };
        let mut layouts = self.terminal_layouts.clone();
        layouts.insert(
            self.terminal_sidebar.session_id.clone(),
            self.terminal_sidebar.layout.clone(),
        );
        let mut tabs = Vec::new();
        for (session, layout) in layouts {
            let panes = [&layout.primary]
                .into_iter()
                .chain(layout.secondary.iter())
                .chain(layout.floating.values());
            for pane in panes {
                for tab in &pane.tabs {
                    if tab.page != "terminal" && tab.id != "terminal" {
                        continue;
                    }
                    if let Some(content_id) = tab.content_key.clone() {
                        tabs.push(TerminalOpenTab {
                            session_id: session.clone(),
                            tab_id: occurrence_key(tab),
                            content_id,
                        });
                    }
                }
            }
        }
        service.retain_tabs(tabs);
    }

    fn terminal_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        for view in self.terminal_views.values() {
            let state = view.state.get_snapshot();
            format!("{:?}", state.phase).hash(&mut hash);
            state.writable.hash(&mut hash);
            state.error.hash(&mut hash);
            state
                .render
                .as_ref()
                .map(|render| render.revision)
                .hash(&mut hash);
            if let Some(info) = state.info.as_ref() {
                format!(
                    "{:?}/{:?}/{:?}/{}/{}/{}",
                    info.state, info.control, info.sandbox_mode, info.cols, info.rows, info.title
                )
                .hash(&mut hash);
            }
        }
        hash.finish()
    }

    fn start_terminal_pump(&mut self, cx: &mut Context<Self>) {
        if self.terminal_pump_started {
            return;
        }
        self.terminal_pump_started = true;
        cx.spawn(async move |view, cx| {
            let mut last = 0_u64;
            loop {
                Timer::after(Duration::from_millis(50)).await;
                let updated = view.update(cx, |this, cx| {
                    let mut dirty = false;
                    while let Ok((session, terminals)) = this.terminal_roster_receiver.try_recv() {
                        this.apply_terminal_roster(session, terminals);
                        dirty = true;
                    }
                    for (key, view) in &this.terminal_views {
                        if let Some(presentation) = this.terminal_presentations.get_mut(key) {
                            presentation.mount(view);
                            let host_state = view.state.get_snapshot();
                            if presentation.apply_render(view.as_ref(), &host_state) {
                                dirty = true;
                            }
                        }
                    }
                    let fingerprint = this.terminal_fingerprint();
                    if dirty || fingerprint != last {
                        last = fingerprint;
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn send(&mut self, _: &SendMessage, _: &mut Window, cx: &mut Context<Self>) {
        self.submit_composer(false, cx);
    }

    fn sidebar_toggle(&self, wide: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let label = cx.t(
            ns::SIDEBAR,
            if self.sidebar_open {
                "toggle.collapse"
            } else {
                "toggle.open"
            },
        );
        let size = if wide {
            sb::ICON_BUTTON
        } else {
            sb::RAIL_BUTTON
        };
        let p = cx.theme().palette;
        let button = if wide {
            icon_button("sidebar-toggle", "panel-left-outline", 16.0, cx)
        } else {
            div()
                .id("sidebar-toggle")
                .group("rail-toggle")
                .flex()
                .items_center()
                .justify_center()
                .size(px(size))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                .child(
                    div()
                        .group_hover("rail-toggle", |s| s.invisible())
                        .child(FishLogo::new(sb::BRAND_MARK)),
                )
                .child(
                    div()
                        .absolute()
                        .invisible()
                        .group_hover("rail-toggle", |s| s.visible())
                        .child(icon("panel-left-outline").size(18.0)),
                )
        };
        let disconnected = self.runtime.read(cx).session_client.is_none()
            && matches!(
                self.connection_indicator,
                Some(ConnectionIndicatorState::Connecting | ConnectionIndicatorState::Disconnected)
            );
        let button = if let Some(badge) = desktop_shell::views::render_desktop_update_badge(
            &self.settings_desktop_update,
            disconnected,
            cx.global::<Catalog>().locale(),
            cx,
        ) {
            button.child(badge)
        } else {
            button
        };
        button
            .relative()
            .track_focus(&self.toggle_focus)
            .focus_ring_inset(cx)
            .tooltip(move |_, cx| cx.new(|_| Tooltip(label.clone())).into())
            .on_click(
                cx.listener(|this, _, window, cx| this.toggle_sidebar(&ToggleSidebar, window, cx)),
            )
    }

    fn new_session_button(&self, wide: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let glass = theme.platform.has_vibrancy();
        let (fill, hover) = if glass {
            (
                p.specific_sidebar_glass_fill,
                p.specific_sidebar_glass_hover,
            )
        } else {
            (p.alias_button_elevated_fill, p.alias_button_floating_hover)
        };
        let label = cx.t(ns::SIDEBAR, "session.new");
        let base = div()
            .id("new-session")
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .cursor_pointer()
            .border(px(sb::NEW_SESSION_BORDER))
            .border_color(p.alias_border_l3)
            .bg(fill)
            .hover(move |s| s.bg(hover))
            .text_color(p.alias_label_primary)
            .track_focus(&self.new_session_focus)
            .focus_ring(cx)
            .on_click(cx.listener(|this, _, window, cx| this.new_session(&NewSession, window, cx)));
        if wide {
            base.flex_1()
                .min_w_0()
                .gap(px(sb::LABEL_GAP))
                .h(px(sb::NEW_SESSION_HEIGHT))
                .px(px(sb::NEW_SESSION_PADDING_X))
                .py(px(sb::NEW_SESSION_PADDING_Y))
                .rounded(px(radius::MD))
                .text_size(px(sb::FONT_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(sb::NEW_SESSION_LINE_HEIGHT))
                .child(
                    icon("new-chat-outline")
                        .medium()
                        .size(16.0)
                        .color(p.alias_label_primary),
                )
                .child(truncated(label))
        } else {
            base.size(px(sb::RAIL_BUTTON))
                .rounded(px(radius::MD))
                .child(
                    icon("new-chat-outline")
                        .size(18.0)
                        .color(p.alias_label_primary),
                )
        }
    }

    fn brand(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(5.0))
            .child(FishLogo::new(sb::BRAND_MARK))
            .child(
                truncated(cx.t(ns::COMMON, "brand.localBuild"))
                    .h(px(sb::BRAND_NAME_LINE_HEIGHT))
                    .text_size(px(17.0))
                    .line_height(px(sb::BRAND_NAME_LINE_HEIGHT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.alias_label_primary),
            )
    }

    fn panel_navigation(&self, wide: bool, window: &mut Window, cx: &App) -> Div {
        let p = cx.theme().palette;
        let mut list = div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(if wide { 2.0 } else { 12.0 }))
            .mb(px(if wide { 8.0 } else { 12.0 }));
        if !wide {
            list = list.items_center();
        }
        let pinned_panel_count = self
            .sidebar_state
            .visible_pinned_panels(&self.sidebar_panels)
            .len();
        for panel in self
            .sidebar_state
            .visible_pinned_panels(&self.sidebar_panels)
        {
            let active = self.sidebar_state.active_panel_id.as_deref() == Some(panel.id.as_str());
            let dispatch = self.sidebar_dispatch.clone();
            let id = panel.id.clone();
            let glyph = panel.icon_glyph;
            let language = cx.global::<Catalog>().locale().code();
            let label = match panel.id.as_str() {
                "plugins" => plugin_copy(language, "panel", &[]),
                "schedules" => ScheduleCopy::manager(language).template("panel").to_owned(),
                _ => panel.label.clone(),
            };
            let unpin_id = panel.id.clone();
            let unpin_dispatch = self.sidebar_dispatch.clone();
            let more_focus = self.sidebar_more_focus.anchor.clone();
            let mut row = div()
                .id(SharedString::from(format!("sidebar-panel-{}", panel.id)))
                .group("sidebar-panel-row")
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::MD))
                .cursor_pointer()
                .when(active, |d| d.bg(p.alias_interactive_bg_hover))
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    dispatch(SidebarAction::SelectPanel(id.clone()), window, cx);
                })
                .child(
                    icon(glyph)
                        .size(if wide { 16.0 } else { 18.0 })
                        .color(if active {
                            p.alias_label_primary
                        } else {
                            p.alias_label_secondary
                        }),
                );
            if wide && panel.id != sidebar_shell::FIXED_PANEL_ID {
                row = row.child(
                    div()
                        .id(SharedString::from(format!(
                            "sidebar-panel-unpin-{}",
                            panel.id
                        )))
                        .absolute()
                        .right(px(6.0))
                        .top(px(6.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(22.0))
                        .rounded(px(radius::XS))
                        .opacity(0.0)
                        .group_hover("sidebar-panel-row", |style| style.opacity(1.0))
                        .hover(move |style| style.bg(p.alias_interactive_bg_active))
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            cx.stop_propagation();
                            window.focus(&more_focus);
                            unpin_dispatch(
                                SidebarAction::SetPinned {
                                    id: unpin_id.clone(),
                                    pinned: false,
                                },
                                window,
                                cx,
                            );
                        })
                        .child(icon("pin-fill").size(14.0).color(p.alias_label_tertiary)),
                );
            }
            if wide {
                list = list.child(
                    row.h(px(32.0))
                        .w_full()
                        .px(px(sb::ROW_PADDING - sb::PAINT_INSET))
                        .justify_start()
                        .gap(px(sb::LABEL_GAP))
                        .child(
                            truncated(label)
                                .text_size(px(sb::FONT_SIZE))
                                .line_height(px(22.0))
                                .text_color(if active {
                                    p.alias_label_primary
                                } else {
                                    p.alias_label_secondary
                                }),
                        ),
                );
            } else {
                list = list.child(row.size(px(sb::RAIL_BUTTON)));
            }
        }
        if self.sidebar_state.has_entry_actions {
            let dispatch = self.sidebar_dispatch.clone();
            let more = div()
                .id(if wide {
                    "sidebar-more"
                } else {
                    "sidebar-rail-more"
                })
                .track_focus(&self.sidebar_more_focus.anchor)
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::MD))
                .cursor_pointer()
                .when(self.sidebar_state.more_open, |d| {
                    d.bg(p.alias_interactive_bg_hover)
                })
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    dispatch(SidebarAction::ToggleMoreMenu, window, cx);
                })
                .child(
                    icon("apps-add-outline")
                        .size(if wide { 16.0 } else { 18.0 })
                        .color(p.alias_label_secondary),
                );
            list = list.child(if wide {
                more.h(px(32.0))
                    .w_full()
                    .px(px(sb::ROW_PADDING - sb::PAINT_INSET))
                    .justify_start()
                    .gap(px(sb::LABEL_GAP))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(sb::FONT_SIZE))
                            .line_height(px(22.0))
                            .text_color(p.alias_label_secondary)
                            .child(sidebar_shell::t(
                                cx.global::<Catalog>().locale(),
                                "panels.more",
                            )),
                    )
            } else {
                more.size(px(sb::RAIL_BUTTON))
            });
            if self.sidebar_state.more_open {
                let entries: Vec<SidebarMenuEntry<'_>> = self
                    .sidebar_panels
                    .iter()
                    .filter(|panel| panel.id != sidebar_shell::FIXED_PANEL_ID)
                    .map(|panel| SidebarMenuEntry {
                        id: panel.id.as_str(),
                        label: panel.label.as_str(),
                        pinned: self.sidebar_state.pins.is_pinned(&panel.id),
                        active: self
                            .sidebar_state
                            .active_panel_id
                            .as_ref()
                            .is_some_and(|active| active == &panel.id),
                    })
                    .collect();
                let entry_focus = self.sidebar_more_focus.entries.clone();
                let focus_lookup = move |id: &str| {
                    entry_focus
                        .get(id)
                        .expect("sidebar More menu entry focus handle")
                        .clone()
                };
                let focus_handles = EntryMenuFocusHandles {
                    entries: &focus_lookup,
                    browse: self.sidebar_more_focus.browse.clone(),
                    create: self.sidebar_more_focus.create.clone(),
                };
                let menu_dispatch = self.sidebar_dispatch.clone();
                let menu_action: entry_customization::MenuAction =
                    Rc::new(move |_, action, window, cx| {
                        // EntryMenuContent's contract is dismiss-before-act for
                        // every row, including pin and footer actions.
                        menu_dispatch(SidebarAction::DismissMoreMenu, window, cx);
                        match action {
                            entry_customization::Action::Open(id) => menu_dispatch(
                                SidebarAction::SelectPanelMore(id.to_owned()),
                                window,
                                cx,
                            ),
                            entry_customization::Action::Pin(id) => menu_dispatch(
                                SidebarAction::SetPinned {
                                    id: id.to_owned(),
                                    pinned: true,
                                },
                                window,
                                cx,
                            ),
                            entry_customization::Action::Browse => {
                                menu_dispatch(SidebarAction::BrowsePlugins, window, cx)
                            }
                            entry_customization::Action::Create => {
                                menu_dispatch(SidebarAction::CreatePlugin, window, cx)
                            }
                        }
                    });
                let panel_icons: HashMap<String, &'static str> = self
                    .sidebar_panels
                    .iter()
                    .map(|panel| (panel.id.clone(), panel.icon_glyph))
                    .collect();
                let entry_icon = move |request: EntryIconRequest<'_>| {
                    let panel_icon = panel_icons
                        .get(request.id)
                        .copied()
                        .unwrap_or("personalization-outline");
                    icon(panel_icon)
                        .size(request.size as f32)
                        .color(if request.active {
                            p.alias_brand_primary
                        } else {
                            p.alias_label_secondary
                        })
                        .into_any_element()
                };
                let content = entry_customization::menu_content_with_focus(
                    EntryRegion::Sidebar,
                    &entries,
                    self.sidebar_panels
                        .iter()
                        .any(|panel| panel.id == sidebar_shell::FIXED_PANEL_ID),
                    cx.global::<Catalog>().locale(),
                    &entry_icon,
                    menu_action,
                    true,
                    &focus_handles,
                    window,
                    cx,
                );

                let mut focus_walk: Vec<(FocusHandle, SidebarAction)> = Vec::new();
                for entry in entries.iter().filter(|entry| !entry.pinned) {
                    if let Some(handles) = self.sidebar_more_focus.entries.get(entry.id) {
                        focus_walk.push((
                            handles.row.clone(),
                            SidebarAction::SelectPanelMore(entry.id.to_owned()),
                        ));
                        focus_walk.push((
                            handles.pin.clone(),
                            SidebarAction::SetPinned {
                                id: entry.id.to_owned(),
                                pinned: true,
                            },
                        ));
                    }
                }
                if self
                    .sidebar_panels
                    .iter()
                    .any(|panel| panel.id == sidebar_shell::FIXED_PANEL_ID)
                {
                    focus_walk.push((
                        self.sidebar_more_focus.browse.clone(),
                        SidebarAction::BrowsePlugins,
                    ));
                }
                focus_walk.push((
                    self.sidebar_more_focus.create.clone(),
                    SidebarAction::CreatePlugin,
                ));
                if !focus_walk.iter().any(|(focus, _)| focus.is_focused(window))
                    && let Some((focus, _)) = focus_walk.first()
                {
                    window.focus(focus);
                }

                let menu_max_width = (f32::from(window.viewport_size().width) - 24.0).max(0.0);
                let outside_dispatch = self.sidebar_dispatch.clone();
                let key_dispatch = self.sidebar_dispatch.clone();
                let anchor_focus = self.sidebar_more_focus.anchor.clone();
                let key_anchor_focus = anchor_focus.clone();
                let mut panel = div()
                    .id("sidebar-more-menu")
                    .flex()
                    .flex_col()
                    .w(px(288.0))
                    .max_w(px(menu_max_width))
                    .gap(px(2.0))
                    .p(px(4.0))
                    .rounded(px(radius::MD))
                    .bg(p.alias_bg_layer_2)
                    .border(px(0.5))
                    .border_color(p.alias_border_l2)
                    .on_mouse_down_out(move |_, window, cx| {
                        outside_dispatch(SidebarAction::DismissMoreMenu, window, cx);
                    })
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let key = event.keystroke.key.as_str();
                        if key == "escape" || (key == "tab" && event.keystroke.modifiers.shift) {
                            cx.stop_propagation();
                            key_dispatch(SidebarAction::DismissMoreMenu, window, cx);
                            window.focus(&key_anchor_focus);
                            return;
                        }
                        let focused = focus_walk
                            .iter()
                            .position(|(focus, _)| focus.is_focused(window));
                        if matches!(key, "down" | "up" | "home" | "end") {
                            cx.stop_propagation();
                            let next = match key {
                                "home" => 0,
                                "end" => focus_walk.len().saturating_sub(1),
                                "down" => focused.map_or(0, |index| (index + 1) % focus_walk.len()),
                                _ => focused.map_or(0, |index| {
                                    if index == 0 {
                                        focus_walk.len() - 1
                                    } else {
                                        index - 1
                                    }
                                }),
                            };
                            if let Some((focus, _)) = focus_walk.get(next) {
                                window.focus(focus);
                            }
                            return;
                        }
                        if key == "tab" {
                            cx.stop_propagation();
                            if let Some((_, action)) =
                                focused.and_then(|index| focus_walk.get(index))
                            {
                                key_dispatch(SidebarAction::DismissMoreMenu, window, cx);
                                key_dispatch(action.clone(), window, cx);
                            } else if let Some((focus, _)) = focus_walk.first() {
                                window.focus(focus);
                            }
                        }
                    })
                    .child(content);
                let menu_x = if wide {
                    self.sidebar_state.width + 8.0
                } else {
                    layout::SIDEBAR_COLLAPSED + 8.0
                };
                let row_height = if wide { 36.0 } else { 38.0 };
                let menu_y =
                    if wide { 126.0 } else { 88.0 } + pinned_panel_count as f32 * row_height;
                list = list.child(deferred(
                    anchored()
                        .position(point(px(menu_x), px(menu_y)))
                        .snap_to_window_with_margin(px(12.0))
                        .child(panel),
                ));
            }
        }
        list
    }

    fn footer_connection_indicator(
        &self,
        cx: &App,
    ) -> Option<dsh_client_ui_primitives::units::u131a::render::ConnectionIndicatorLabels> {
        let locale = cx.global::<Catalog>().locale();
        Some(
            dsh_client_ui_primitives::units::u131a::render::ConnectionIndicatorLabels {
                disconnected: settings_shell::copy(locale, "connection.error"),
                connecting: settings_shell::copy(locale, "connection.connecting"),
                recovered: settings_shell::copy(locale, "connection.connected"),
                reconnect_action: settings_shell::copy(locale, "connection.reconnect"),
                restart_action: settings_shell::copy(locale, "connection.restart"),
            },
        )
    }

    fn settings_trigger(&self, wide: bool, cx: &App) -> Div {
        // Backend/session reachability is not the same fact as a settings
        // read failure. Once the typed Host client is installed the shell is
        // connected; settings errors stay inside the Settings surface.
        let connected = self.runtime.read(cx).session_client.is_some();
        let indicator = if connected {
            None
        } else {
            self.connection_indicator
        };
        settings_shell::render_trigger(
            wide,
            self.settings_state.open,
            &self.settings_shortcut(),
            indicator,
            &self.settings_desktop_update,
            &self.settings_trigger_focus,
            cx.global::<Catalog>().locale(),
            &self.settings_dispatch,
            cx,
        )
    }

    fn sidebar(
        &self,
        width: f32,
        drawer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let platform = theme.platform;
        let wide = self.sidebar_open;
        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .w(px(width))
            .overflow_hidden();
        root = if platform.has_vibrancy() && !drawer {
            root.bg(p.specific_sidebar_tint)
                .child(div().absolute().inset_0().bg(linear_gradient(
                    180.0,
                    linear_color_stop(p.specific_sidebar_wash_top, 0.0),
                    linear_color_stop(p.specific_sidebar_wash_bottom, 1.0),
                )))
        } else {
            root.bg(p.specific_sidebar_fill)
        };
        if !drawer && !platform.has_vibrancy() {
            root = root.border_r(px(0.5)).border_color(p.alias_border_l1);
        }
        let navigation = cx.t(ns::SIDEBAR, "navigation.label");
        let workspace_notice = self.workspace_notice.clone().map(|message| {
            div()
                .mx(px(sb::ROW_PADDING - sb::PAINT_INSET))
                .mb(px(6.0))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(radius::SM))
                .bg(p.specific_input_major)
                .text_size(px(11.0))
                .line_height(px(16.0))
                .text_color(p.alias_state_warn_label)
                .child(truncated(SharedString::from(message)))
        });
        let content = if wide {
            let mut column = div()
                .relative()
                .flex()
                .flex_col()
                .size_full()
                .py(px(sb::BLOCK_PADDING))
                .px(px(sb::INLINE_PADDING))
                .text_size(px(sb::FONT_SIZE))
                .text_color(p.alias_label_primary);
            if platform == Platform::MacOs {
                column = column.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_end()
                        .h(px(sb::TOP_STRIP_HEIGHT))
                        .mt(px(-sb::BLOCK_PADDING))
                        .mx(px(-sb::INLINE_PADDING))
                        .px(px(sb::INLINE_PADDING + sb::PAINT_INSET))
                        .window_drag_region()
                        .child(self.sidebar_toggle(true, cx)),
                );
            }
            let mut logo_row = div()
                .flex()
                .flex_none()
                .items_center()
                .justify_end()
                .gap(px(sb::LOGO_ROW_GAP))
                .h(px(sb::LOGO_ROW_HEIGHT))
                .pt(px(8.0))
                .pb(px(8.0))
                .pl(px(8.0))
                .window_drag_region()
                .child(self.brand(cx));
            if platform == Platform::MacOs {
                logo_row = logo_row.mt(px(-sb::TOP_STRIP_LOGO_OVERLAP));
            } else {
                logo_row = logo_row.child(self.sidebar_toggle(true, cx));
            }
            column
                .child(logo_row)
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(sb::LABEL_GAP))
                        .mx(px(sb::PAINT_INSET + 1.0))
                        .mb(px(6.0))
                        .child(self.new_session_button(true, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .px(px(sb::PAINT_INSET))
                        .child(self.panel_navigation(true, window, cx))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_h_0()
                                .w(px((width - 22.0).max(0.0)))
                                .when_some(workspace_notice, |column, notice| column.child(notice))
                                .child(self.workspace_browser.clone()),
                        ),
                )
                .child(self.account_ui.read(cx).render_notices())
                .child({
                    let connected = self.runtime.read(cx).session_client.is_some();
                    let indicator = if connected {
                        None
                    } else {
                        self.connection_indicator
                    };
                    let installing = self
                        .settings_desktop_update
                        .presentation
                        .as_ref()
                        .is_some_and(|state| state.phase == DesktopUpdatePhase::Installing);
                    let locale = cx.global::<Catalog>().locale();
                    let account_shortcut = self.settings_shortcut().keys;
                    let mut footer = div().flex().flex_none().items_center().gap(px(4.0)).child(
                        div().flex().flex_1().min_w_0().child(
                            self.account_ui.update(cx, |ui, cx| {
                                ui.set_shell(
                                    locale,
                                    true,
                                    (!account_shortcut.is_empty())
                                        .then_some(account_shortcut.clone()),
                                    false,
                                    cx,
                                );
                                ui.render_menu(window, cx)
                            }),
                        ),
                    );
                    if !installing {
                        if let Some(state) = indicator {
                            use dsh_client_ui_primitives::units::u131a::behavior::ConnectionIndicatorState as PrimitiveConnectionState;
                            let primitive_state = match state {
                                ConnectionIndicatorState::Connecting => PrimitiveConnectionState::Connecting,
                                ConnectionIndicatorState::Disconnected => PrimitiveConnectionState::Disconnected,
                                ConnectionIndicatorState::Recovered => PrimitiveConnectionState::Recovered,
                            };
                            let dispatch = self.settings_dispatch.clone();
                            let reconnect: dsh_client_ui_primitives::units::u131a::render::UiAction =
                                Rc::new(move |window, cx| {
                                    dispatch(settings_shell::Gesture::Reconnect, window, cx);
                                });
                            if let Some(labels) = self.footer_connection_indicator(cx) {
                                footer = footer.child(
                                    dsh_client_ui_primitives::units::u131a::render::connection_indicator(
                                        primitive_state,
                                        &labels,
                                        false,
                                        reconnect,
                                        cx,
                                    ),
                                );
                            }
                        }
                    }
                    let desktop_hidden = indicator.is_some() && !installing;
                    if let Some(update) = desktop_shell::views::render_desktop_update_indicator(
                        true,
                        desktop_hidden,
                        &self.settings_desktop_update,
                        locale,
                        &self.settings_dispatch,
                        cx,
                    ) {
                        footer = footer.child(update);
                    }
                    footer
                })
        } else {
            div()
                .flex()
                .flex_col()
                .items_center()
                .size_full()
                .gap(px(sb::RAIL_GAP))
                .pt(px(sb::RAIL_PADDING_TOP
                    + if platform == Platform::MacOs {
                        sb::TOP_STRIP_HEIGHT - sb::RAIL_PADDING_TOP
                    } else {
                        0.0
                    }))
                .px(px(sb::RAIL_PADDING_X))
                .pb(px(sb::RAIL_PADDING_BOTTOM))
                .window_drag_region()
                .child(self.sidebar_toggle(false, cx))
                .child(self.new_session_button(false, cx))
                .child(self.panel_navigation(false, window, cx))
                .child(div().flex_1())
                .child(self.account_ui.read(cx).render_notices())
                .child({
                    let locale = cx.global::<Catalog>().locale();
                    let account_shortcut = self.settings_shortcut().keys;
                    self.account_ui.update(cx, |ui, cx| {
                        ui.set_shell(
                            locale,
                            false,
                            (!account_shortcut.is_empty()).then_some(account_shortcut.clone()),
                            false,
                            cx,
                        );
                        ui.render_menu(window, cx)
                    })
                })
        };
        root.child(content)
    }

    /// Complete right-dock surface: simultaneous docked panes, the oracle's
    /// zero-layout-room split divider, and floating panes layered above it.
    fn terminal_sidebar(
        &mut self,
        width: f32,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let layout = self.terminal_sidebar.layout.clone();
        let ratio = clamp_split_ratio(layout.split_ratio);
        let has_secondary = layout.secondary.is_some();
        let primary_width = if has_secondary {
            (width * ratio).max(1.0)
        } else {
            width
        };
        let secondary_width = if has_secondary {
            (width - primary_width).max(1.0)
        } else {
            0.0
        };
        let chrome_in_primary = !has_secondary;
        let viewport_width = f32::from(window.viewport_size().width);
        let viewport_height = f32::from(window.viewport_size().height);
        let surface_left = viewport_width - width;
        let p = cx.theme().palette;
        let mut surface = div()
            .id("right-dock-surface")
            .relative()
            .flex()
            .flex_none()
            .w(px(width))
            .h_full()
            .text_color(p.alias_label_primary);
        let primary = self.terminal_pane(
            &layout.primary.id,
            primary_width,
            height,
            chrome_in_primary,
            false,
            window,
            cx,
        );
        let mut docked = div().flex().flex_row().flex_1().min_w_0().h_full().child(
            div()
                .flex_none()
                .w(px(primary_width))
                .h_full()
                .child(primary),
        );
        if let Some(secondary) = layout.secondary.clone() {
            let drag_width = width;
            let divider_hit = div()
                .id("right-dock-split-divider-hit")
                .absolute()
                .left(px(-4.0))
                .top_0()
                .bottom_0()
                .w(px(8.0))
                .cursor(CursorStyle::ResizeLeftRight)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                        this.right_split_drag = Some((
                            f32::from(event.position.x),
                            this.terminal_sidebar.layout.split_ratio,
                        ));
                        let _ = drag_width;
                        cx.stop_propagation();
                    }),
                );
            docked = docked
                .child(
                    div()
                        .id("right-dock-split-divider")
                        .relative()
                        .flex_none()
                        .w(px(0.0))
                        .h_full()
                        .child(
                            div()
                                .absolute()
                                .left(px(-0.25))
                                .top_0()
                                .bottom_0()
                                .w(px(0.5))
                                .bg(p.alias_border_l4),
                        )
                        .child(divider_hit),
                )
                .child(div().flex_none().w(px(secondary_width)).h_full().child(
                    self.terminal_pane(
                        &secondary.id,
                        secondary_width,
                        height,
                        true,
                        false,
                        window,
                        cx,
                    ),
                ));
        }
        surface = surface.child(docked);

        let mut floating: Vec<_> = layout.floating.values().cloned().collect();
        floating.sort_by_key(|pane| pane.z);
        for pane in floating {
            let raw_x = pane.x.unwrap_or(72.0);
            let raw_y = pane.y.unwrap_or(72.0);
            let pane_width = pane.width.max(220.0);
            let pane_height = pane.height.unwrap_or(300.0).max(140.0);
            let (clamped_x, clamped_y) = clamp_floating_position(
                raw_x,
                raw_y,
                pane_width,
                pane_height,
                viewport_width,
                viewport_height,
            );
            let local_x = clamped_x - surface_left;
            let pane_id = pane.id.clone();
            let move_state = RightFloatDrag {
                pane_id: pane_id.clone(),
                origin_x: 0.0,
                origin_y: 0.0,
                x: clamped_x,
                y: clamped_y,
                width: pane_width,
                height: pane_height,
                resize: false,
            };
            let resize_state = RightFloatDrag {
                resize: true,
                ..move_state.clone()
            };
            let dock_pane_id = pane_id.clone();
            let close_pane_id = pane_id.clone();
            let raise_pane_id = pane_id.clone();
            let body =
                self.terminal_pane(&pane.id, pane_width, pane_height, false, true, window, cx);
            surface = surface.child(
                div()
                    .id(SharedString::from(format!("right-float-{pane_id}")))
                    .absolute()
                    .left(px(local_x))
                    .top(px(clamped_y))
                    .w(px(pane_width))
                    .h(px(pane_height))
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded(px(radius::LG))
                    .border(px(0.5))
                    .border_color(p.alias_border_l2)
                    .bg(p.alias_bg_layer_2)
                    .shadow_lg()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            let _ = this.terminal_sidebar.raise_floating(&raise_pane_id);
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("right-float-grip-{pane_id}")))
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(38.0))
                            .cursor(CursorStyle::OpenHand)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                    let mut drag = move_state.clone();
                                    drag.origin_x = f32::from(event.position.x);
                                    drag.origin_y = f32::from(event.position.y);
                                    this.right_float_drag = Some(drag);
                                    cx.stop_propagation();
                                }),
                            ),
                    )
                    .child(body)
                    .child(
                        div()
                            .id(SharedString::from(format!("right-float-dock-{pane_id}")))
                            .absolute()
                            .top(px(14.0))
                            .right(px(34.0))
                            .size(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .text_color(p.alias_label_secondary)
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let _ = this.terminal_sidebar.dock(&dock_pane_id);
                                cx.stop_propagation();
                                cx.notify();
                            }))
                            .child(icon("panel-left-outline").size(15.0)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("right-float-close-{pane_id}")))
                            .absolute()
                            .top(px(14.0))
                            .right(px(6.0))
                            .size(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .text_color(p.alias_label_secondary)
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(pane) =
                                    this.terminal_sidebar.layout.floating.get(&close_pane_id)
                                    && let Some(active) = pane.active.clone()
                                {
                                    this.close_terminal_tab(&active);
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }))
                            .child(icon("close-outline").size(15.0)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("right-float-resize-{pane_id}")))
                            .absolute()
                            .right_0()
                            .bottom_0()
                            .size(px(20.0))
                            .cursor(CursorStyle::ResizeUpRightDownLeft)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                    let mut drag = resize_state.clone();
                                    drag.origin_x = f32::from(event.position.x);
                                    drag.origin_y = f32::from(event.position.y);
                                    this.right_float_drag = Some(drag);
                                    cx.stop_propagation();
                                }),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .right(px(4.0))
                                    .bottom(px(4.0))
                                    .w(px(8.0))
                                    .h(px(8.0))
                                    .border_r(px(1.5))
                                    .border_b(px(1.5))
                                    .border_color(p.alias_label_caption)
                                    .rounded_br(px(4.0))
                                    .opacity(0.75),
                            ),
                    ),
            );
        }
        surface
    }

    fn terminal_pane(
        &mut self,
        pane_id: &str,
        width: f32,
        height: f32,
        chrome: bool,
        floating: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let pane = self
            .right_pane(pane_id)
            .unwrap_or_else(|| SidebarPaneState::new(pane_id, SidebarPaneKind::Primary));
        let (platform, p) = {
            let theme = cx.theme();
            (theme.platform, theme.palette)
        };
        let title = terminal_copy(cx, "title", &[]);
        let new_label = terminal_copy(cx, "new", &[]);
        let active_tab = self.right_tab_in_pane(&pane);
        let active_tab_key = active_tab.as_ref().map(occurrence_key);
        let active_tab_kind = active_tab.as_ref().map(|tab| tab.id.clone());
        if active_tab_kind.as_deref() != Some("files") {
            self.files_navigator
                .update(cx, |view, _| view.set_fill_width(false));
        }
        let body_height = (height - 38.0).max(80.0);
        let terminal_size = self.theme_snapshot.font_sizes.get(FontRole::Terminal) as f32;
        let terminal_scale = terminal_size / 13.0;
        let terminal_cell_width = 7.8 * terminal_scale;
        let terminal_line_height = 18.0 * terminal_scale;
        let terminal_family = Self::configured_family(
            self.theme_snapshot.font_families.get(FontRole::Terminal),
            "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
        );
        let active = active_tab_key
            .as_deref()
            .and_then(|key| self.terminal_for_key(key))
            .map(|(key, view)| {
                let session = self.terminal_sidebar.session_id.clone();
                let host_state = view.state.get_snapshot();
                let cache_key = (session.clone(), key.clone());
                let scroll = self
                    .terminal_scrolls
                    .entry((session, key.clone()))
                    .or_insert_with(ScrollHandle::new)
                    .clone();
                let scroll_top = -f32::from(scroll.offset().y);
                let scroll_bottom = f32::from(scroll.max_offset().height);
                let presentation = self.terminal_presentations.entry(cache_key).or_default();
                presentation.mount(&view);
                presentation.observe_scroll(scroll_top, scroll_bottom);
                presentation.apply_render(view.as_ref(), &host_state);
                let projected = presentation.view_state(&host_state);
                if projected.writable
                    && let Some((cols, rows)) = fit_grid(
                        width - 16.0,
                        body_height,
                        terminal_cell_width,
                        terminal_line_height,
                        projected.max_cols,
                        projected.max_rows,
                    )
                    && (projected.cols != cols || projected.rows != rows)
                    && presentation.resize_pending() != Some((cols as usize, rows as usize))
                {
                    presentation.resize_host(cols as usize, rows as usize);
                    view.resize(cols as usize, rows as usize);
                }
                let projected = presentation.view_state(&host_state);
                let cursor = (
                    projected.styled_screen.cursor_row,
                    projected.styled_screen.cursor_col,
                    projected.styled_screen.cursor_hidden,
                );
                let follow = presentation.follows_scroll_bottom();
                (key, view, projected, cursor, scroll, follow)
            });
        if let Some((_, _, _, _, scroll, true)) = active.as_ref() {
            scroll.scroll_to_bottom();
        }

        let mut strip = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(38.0))
            .pt(px(10.0))
            .pl(px(10.0))
            .pr(px(6.0))
            .gap(px(4.0))
            .overflow_hidden();
        let strip_scroll = self
            .right_strip_scrolls
            .entry(pane_id.to_owned())
            .or_insert_with(ScrollHandle::new)
            .clone();
        let mut chips = div()
            .id(SharedString::from(format!("right-strip-tabs-{pane_id}")))
            .flex()
            .items_center()
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(&strip_scroll);
        let docked_tab_count = self.terminal_sidebar.layout.primary.tabs.len()
            + self
                .terminal_sidebar
                .layout
                .secondary
                .as_ref()
                .map_or(0, |pane| pane.tabs.len());
        for tab in pane.tabs.clone() {
            let key = occurrence_key(&tab);
            let active_key = pane.active.as_deref() == Some(key.as_str());
            let view_key = (self.terminal_sidebar.session_id.clone(), key.clone());
            let host_info = self
                .terminal_views
                .get(&view_key)
                .and_then(|view| view.state.get_snapshot().info);
            let terminal_title = if tab.guide {
                sidebar_copy(cx, "tab.guide.title", &[]).to_string()
            } else {
                host_info
                    .as_ref()
                    .map(|info| info.title.clone())
                    .or(tab.title.clone())
                    .unwrap_or_else(|| title.to_string())
            };
            let agent_controlled = host_info.as_ref().is_some_and(|info| {
                info.origin == HostTerminalParty::Agent && info.control == HostTerminalParty::Agent
            });
            let sandbox_badge = !agent_controlled
                && host_info.as_ref().is_some_and(|info| {
                    matches!(
                        info.sandbox_mode,
                        Some(HostSandboxMode::ReadOnly | HostSandboxMode::WorkspaceWrite)
                    )
                });
            let renameable_terminal = tab.id == "terminal" || tab.page == "terminal";
            let editing_title = self
                .terminal_rename
                .as_ref()
                .filter(|(rename_key, _, _)| rename_key == &key)
                .map(|(_, _, draft)| draft.clone());
            let select_key = key.clone();
            let close_key = key.clone();
            let menu_key = key.clone();
            let hide_close = tab.guide && !floating && docked_tab_count == 1;
            let drag_key = key.clone();
            let drag_pane_id = pane.id.clone();
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("terminal-tab-{key}")))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .h(px(28.0))
                    .px(px(10.0))
                    .min_w(px(80.0))
                    .max_w(px(170.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .when(active_key, |this| this.bg(p.alias_markdown_tag))
                    .text_color(if active_key {
                        p.alias_label_primary
                    } else {
                        p.alias_label_secondary
                    })
                    .when(
                        self.right_tab_drag
                            .as_ref()
                            .is_some_and(|drag| drag.key == key),
                        |this| this.opacity(0.4),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            if renameable_terminal && event.click_count >= 2 {
                                this.begin_terminal_rename(&drag_key, window, cx);
                                cx.stop_propagation();
                                return;
                            }
                            this.right_tab_drag = Some(RightTabDrag {
                                key: drag_key.clone(),
                                pane_id: drag_pane_id.clone(),
                                origin_x: f32::from(event.position.x),
                                origin_y: f32::from(event.position.y),
                                x: f32::from(event.position.x),
                                y: f32::from(event.position.y),
                            });
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            this.right_tab_menu = Some(menu_key.clone());
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.right_tab_menu = None;
                        this.select_terminal_tab(&select_key);
                        window.focus(&this.terminal_focus);
                        cx.notify();
                    }))
                    .child(match tab.id.as_str() {
                        "guide" => inline_svg_current_color(
                            GUIDE_COMPASS_SVG,
                            16.0,
                            p.alias_label_tertiary,
                        )
                        .into_any_element(),
                        "files" => inline_svg(GUIDE_FILES_ARTWORK_SVG, 16.0).into_any_element(),
                        "browser" => inline_svg(GUIDE_BROWSER_ARTWORK_SVG, 16.0).into_any_element(),
                        "text" => {
                            FileTypeIcon::path(tab.title.clone().unwrap_or_else(|| "file".into()))
                                .size(16.0)
                                .render(cx)
                                .into_any_element()
                        }
                        _ => icon("api-outline").size(16.0).into_any_element(),
                    })
                    .when(agent_controlled, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .px(px(3.0))
                                .rounded(px(3.0))
                                .text_size(px(9.0))
                                .bg(p.alias_state_business_tertiary)
                                .text_color(p.alias_state_business_primary)
                                .child(terminal_copy(cx, "badge.agent", &[])),
                        )
                    })
                    .when(sandbox_badge, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .px(px(3.0))
                                .rounded(px(3.0))
                                .text_size(px(9.0))
                                .bg(p.alias_state_warn_tertiary)
                                .text_color(p.alias_state_warn_primary)
                                .child(terminal_copy(cx, "badge.sandbox", &[])),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .when_some(editing_title.clone(), |container, draft| {
                                container.child(
                                    div()
                                        .w(px(120.0))
                                        .min_w(px(48.0))
                                        .max_w_full()
                                        .px(px(4.0))
                                        .bg(p.alias_bg_layer_1)
                                        .border(px(0.5))
                                        .border_color(p.alias_border_l3)
                                        .rounded(px(radius::SM))
                                        .track_focus(&self.terminal_rename_focus)
                                        .on_key_down(cx.listener(Self::terminal_rename_key))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|_, _, _, cx| cx.stop_propagation()),
                                        )
                                        .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                                            this.commit_terminal_rename(window, cx);
                                        }))
                                        .child(SharedString::from(draft)),
                                )
                            })
                            .when(editing_title.is_none(), |container| {
                                container.child(truncated(terminal_title))
                            }),
                    )
                    .when(!hide_close, |this| {
                        this.child(
                            div()
                                .id(SharedString::from(format!("terminal-close-{close_key}")))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(20.0))
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .hover(move |style| style.bg(p.alias_button_tool_bar_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.close_terminal_tab(&close_key);
                                    cx.stop_propagation();
                                    cx.notify();
                                }))
                                .child(icon("close-outline").size(14.0)),
                        )
                    }),
            );
        }
        strip = strip.child(chips);
        strip = strip.child(
            div()
                .id("terminal-new-tab")
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .tooltip({
                    let label = new_label.clone();
                    move |_, cx| cx.new(|_| Tooltip(label.clone())).into()
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.terminal_sidebar.open_guide();
                    cx.notify();
                }))
                .child(icon("plus-outline").size(15.0).color(p.alias_label_primary)),
        );
        strip = strip.child(div().flex_1().min_w_0());
        if !floating && let Some(split_key) = pane.active.clone() {
            strip = strip.child(
                div()
                    .id("terminal-split-pane")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .text_color(p.alias_label_secondary)
                    .when(self.terminal_sidebar.layout.secondary.is_some(), |this| {
                        this.opacity(0.4)
                    })
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.terminal_sidebar.layout.secondary.is_none() {
                            let _ = this.terminal_sidebar.split(&split_key);
                        }
                        cx.notify();
                    }))
                    .child(icon("compare-split-outline").size(15.0)),
            );
        }
        let fullscreen = self.terminal_sidebar.layout.fullscreen;
        if chrome {
            strip = strip.child(
                div()
                    .id("terminal-toggle-fullscreen")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .text_color(p.alias_label_secondary)
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.terminal_sidebar.toggle_fullscreen();
                        cx.notify();
                    }))
                    .child(
                        icon(if fullscreen {
                            "sidebar-right-exit-fullscreen"
                        } else {
                            "sidebar-right-fullscreen"
                        })
                        .size(15.0),
                    ),
            );
            strip = strip.child(
                div()
                    .id("terminal-sidebar-collapse")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .text_color(p.alias_label_secondary)
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_terminal(&ToggleTerminal, window, cx)
                    }))
                    .child(icon("panel-left-outline").size(15.0)),
            );
        }

        let mut body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .pt(px(8.0))
            .bg(p.alias_bg_base);
        if let Some((
            _key,
            view,
            state,
            (cursor_row, cursor_col, cursor_hidden),
            terminal_scroll,
            _,
        )) = active
        {
            let status = terminal_status(&state);
            let ended = matches!(
                status,
                Some(TerminalStatus::Exited(_)) | Some(TerminalStatus::Closed)
            );
            let retry = !ended
                && matches!(
                    state.phase,
                    TerminalPhase::Failed | TerminalPhase::Disconnected
                );
            let readonly = state.phase == TerminalPhase::Connected
                && state.process_state == Some(TerminalProcessState::Running)
                && !state.writable;
            if status.is_some() || retry || readonly {
                let mut row = div()
                    .flex()
                    .flex_none()
                    .flex_wrap()
                    .items_center()
                    .min_h(px(28.0))
                    .px(px(12.0))
                    .py(px(5.0))
                    .gap(px(8.0))
                    .bg(p.alias_bg_layer_2)
                    .text_size(px(13.0))
                    .text_color(p.alias_label_primary);
                if let Some(status) = status {
                    let code = state
                        .exit_code
                        .map_or_else(|| "—".into(), |code| code.to_string());
                    let text = if matches!(status, TerminalStatus::Exited(_)) {
                        terminal_copy(cx, status_locale_key(&status), &[("code", &code)])
                    } else {
                        terminal_copy(cx, status_locale_key(&status), &[])
                    };
                    row = row.child(text);
                }
                if readonly {
                    let control_view = view.clone();
                    row = row.child(terminal_copy(cx, "readonly", &[])).child(
                        div()
                            .id("terminal-take-control")
                            .px(px(8.0))
                            .h(px(22.0))
                            .flex()
                            .items_center()
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(p.alias_button_tool_bar_fill)
                            .text_color(p.alias_label_primary)
                            .hover(move |style| style.bg(p.alias_button_tool_bar_hover))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                control_view.connect();
                                cx.notify();
                            }))
                            .child(terminal_copy(cx, "control", &[])),
                    );
                }
                if retry {
                    let reconnect_view = view.clone();
                    let refresh_view = view.clone();
                    let runtime = self.runtime_handle.clone();
                    let has_info = state.process_state.is_some();
                    row = row.child(
                        div()
                            .id("terminal-reconnect")
                            .px(px(8.0))
                            .h(px(22.0))
                            .flex()
                            .items_center()
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(p.alias_button_tool_bar_fill)
                            .text_color(p.alias_label_primary)
                            .hover(move |style| style.bg(p.alias_button_tool_bar_hover))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                if has_info {
                                    reconnect_view.connect();
                                } else {
                                    let refresh_view = refresh_view.clone();
                                    runtime.spawn(async move {
                                        let _ = refresh_view.refresh().await;
                                    });
                                }
                                cx.notify();
                            }))
                            .child(terminal_copy(
                                cx,
                                if state.phase == TerminalPhase::Disconnected {
                                    "reconnect"
                                } else {
                                    "retry"
                                },
                                &[],
                            )),
                    );
                }
                if ended {
                    row = row.child(
                        div()
                            .id("terminal-new-ended")
                            .px(px(8.0))
                            .h(px(22.0))
                            .flex()
                            .items_center()
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(p.alias_button_tool_bar_fill)
                            .text_color(p.alias_label_primary)
                            .hover(move |style| style.bg(p.alias_button_tool_bar_hover))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_terminal(None, window, cx)
                            }))
                            .child(new_label.clone()),
                    );
                }
                body = body.child(row);
            }
            let row_height = terminal_line_height;
            const OVERSCAN_ROWS: usize = 4;
            let rows = terminal_visible_rows(&state.styled_screen);
            let row_count = rows.len();
            let total_rows = row_count.max(1);
            let scroll_top = (-f32::from(terminal_scroll.offset().y)).max(0.0);
            let viewport_height = f32::from(terminal_scroll.bounds().size.height).max(row_height);
            let (first, last) = terminal_row_window(
                row_count,
                scroll_top,
                viewport_height,
                row_height,
                OVERSCAN_ROWS,
            );
            let trailing_rows = total_rows.saturating_sub(last);
            let cursor_screen_y = cursor_row as f32 * terminal_line_height - scroll_top;
            let cursor_visible = cursor_screen_y >= 0.0 && cursor_screen_y <= viewport_height;
            let focused = self.terminal_focus.is_focused(window);
            let (cursor_fill, _) =
                terminal_cursor_colors(&state.theme, p.alias_label_primary, p.alias_bg_layer_1);
            let mut screen_rows = div()
                .relative()
                .flex()
                .flex_col()
                .min_w_0()
                .h(px(total_rows as f32 * row_height))
                .child(div().flex_none().h(px(first as f32 * row_height)))
                .children(rows[first..last].iter().map(|row| {
                    div()
                        .h(px(row_height))
                        .whitespace_nowrap()
                        .child(terminal_row_styled_text(
                            row,
                            &state.theme,
                            p.alias_label_primary,
                            p.alias_bg_base,
                        ))
                        .into_any_element()
                }))
                .child(div().flex_none().h(px(trailing_rows as f32 * row_height)));
            body = body.child(
                div()
                    .id("terminal-screen")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .p(px(8.0))
                    .bg(p.alias_bg_base)
                    .text_color(if focused {
                        p.alias_label_primary
                    } else {
                        p.alias_label_secondary
                    })
                    .font_family(terminal_family.clone())
                    .text_size(px(terminal_size))
                    .line_height(px(terminal_line_height))
                    .track_focus(&self.terminal_focus)
                    .focus_ring(cx)
                    .on_key_down(cx.listener(Self::terminal_key))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            window.focus(&this.terminal_focus);
                            cx.notify();
                        }),
                    )
                    .relative()
                    .when(
                        focused
                            && state.process_state == Some(TerminalProcessState::Running)
                            && !cursor_hidden
                            && cursor_visible,
                        |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .left(px(8.0 + cursor_col as f32 * terminal_cell_width))
                                    .top(px(8.0 + cursor_screen_y))
                                    .w(px(terminal_cell_width.max(4.0)))
                                    .h(px((terminal_line_height - 1.0).max(4.0)))
                                    .rounded(px(1.0))
                                    .bg(cursor_fill)
                                    .opacity(0.75),
                            )
                        },
                    )
                    .child(scroll_area(
                        "terminal-scroll",
                        &terminal_scroll,
                        Elevation::L1,
                        screen_rows,
                        cx,
                    )),
            );
            let issue_error = state
                .issue
                .map(|issue| terminal_copy(cx, issue.locale_key(), &[]).to_string());
            if let Some(error) = issue_error.or(state.error).or(self.terminal_error.clone()) {
                body = body.child(
                    div()
                        .flex_none()
                        .px(px(12.0))
                        .py(px(10.0))
                        .bg(p.alias_bg_layer_2)
                        .text_size(px(13.0))
                        .text_color(p.alias_label_primary)
                        .child(terminal_copy(cx, "failed", &[("message", &error)])),
                );
            }
        } else if active_tab_kind.as_deref() == Some("files") {
            self.files_navigator
                .update(cx, |view, _| view.set_fill_width(true));
            let root_path = self
                .workspace
                .as_ref()
                .map(|workspace| workspace.root().display().to_string())
                .unwrap_or_default();
            let search_open = self
                .files_navigator
                .read(cx)
                .controller
                .state()
                .search_visible;
            let mut header = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .h(px(38.0))
                .pl(px(16.0))
                .pr(px(6.0))
                .border_b(px(0.5))
                .border_color(p.alias_border_l3)
                .text_size(px(13.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .mr(px(12.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_color(p.alias_label_primary)
                        .child(truncated(root_path)),
                )
                .child(
                    div()
                        .id("files-page-reload")
                        .size(px(28.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .text_color(p.alias_label_secondary)
                        .hover(move |style| {
                            style
                                .bg(p.alias_interactive_bg_hover)
                                .text_color(p.alias_label_primary)
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.refresh_workspace(cx);
                        }))
                        .child(icon("refresh-outline").size(15.0)),
                )
                .child(
                    div()
                        .id("files-page-search-toggle")
                        .size(px(28.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .text_color(if search_open {
                            p.alias_label_primary
                        } else {
                            p.alias_label_secondary
                        })
                        .when(search_open, |this| this.bg(p.alias_interactive_bg_active))
                        .hover(move |style| {
                            style
                                .bg(p.alias_interactive_bg_hover)
                                .text_color(p.alias_label_primary)
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.files_navigator.update(cx, |view, cx| {
                                view.toggle_search();
                                cx.notify();
                            });
                        }))
                        .child(icon("search-outline").size(15.0)),
                );
            let mut files_body = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .bg(p.alias_bg_base)
                .child(header);
            if let Some(error) = self.workspace_error.clone() {
                files_body = files_body.child(
                    div()
                        .px(px(12.0))
                        .py(px(5.0))
                        .bg(p.alias_bg_layer_2)
                        .text_color(p.alias_label_primary)
                        .child(error),
                );
            }
            body = body.child(
                files_body.child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .child(self.files_navigator.clone()),
                ),
            );
        } else if active_tab_kind.as_deref() == Some("text") {
            let resource = active_tab
                .as_ref()
                .and_then(|tab| tab.resource.as_deref())
                .map(str::to_owned);
            let addressed_path = resource
                .as_deref()
                .and_then(|address| match parse_file_address(address)? {
                    FileAddress::Session { path, .. } | FileAddress::Absolute { path } => {
                        Some(path)
                    }
                });
            let workspace_path = addressed_path.and_then(|path| {
                self.workspace.as_ref().and_then(|workspace| {
                    workspace.workspace_relative(&path).or_else(|| {
                        let root = workspace.root().to_string_lossy().replace('\\', "/");
                        path.strip_prefix(&format!("{root}/"))
                            .map(|relative| relative.trim_matches('/').to_owned())
                    })
                })
            });
            if let Some(path) = workspace_path {
                self.activate_document_path(path, cx);
                body = body.child(self.document_preview.clone());
            } else {
                body = body.child(
                    div()
                        .p(px(12.0))
                        .text_color(p.alias_label_tertiary)
                        .child(sidebar_copy(cx, "tab.unavailable", &[])),
                );
            }
        } else if active_tab_kind.as_deref() == Some("browser") {
            if let Some(key) = active_tab_key.clone() {
                let browser = self.ensure_browser_view(&key, cx);
                body = body.child(browser);
            } else {
                body = body.child(
                    div()
                        .p(px(12.0))
                        .text_color(p.alias_label_tertiary)
                        .child(sidebar_copy(cx, "tab.unavailable", &[])),
                );
            }
        } else {
            let description = terminal_copy(cx, "description", &[]);
            let terminal_entry_title = terminal_copy(cx, "new", &[]);
            let mut guide = div()
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(14.0))
                .px(px(24.0))
                .py(px(14.0))
                .id("terminal-guide-scroll")
                .overflow_y_scroll()
                .child(
                    div()
                        .flex_none()
                        .w(px(56.0))
                        .h(px(56.0))
                        .mb(px(16.0))
                        .text_color(p.specific_guide_hero)
                        .child(inline_svg_current_color(
                            GUIDE_COMPASS_SVG,
                            56.0,
                            p.specific_guide_hero,
                        )),
                );

            let trigger = div()
                .id("terminal-shell-menu-trigger")
                .flex_none()
                .w(px(20.0))
                .h(px(20.0))
                .items_center()
                .justify_center()
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|style| style.bg(p.alias_interactive_bg_hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    if this.terminal_shell_menu_open {
                        this.close_terminal_shell_menu();
                    } else {
                        this.terminal_shell_menu_open = true;
                        this.request_terminal_shells(cx);
                    }
                    cx.notify();
                }))
                .child(
                    icon("chevron-down-outline")
                        .size(14.0)
                        .color(p.alias_label_tertiary),
                );
            let mut shell_anchor = div().relative().flex_none().child(trigger);
            if self.terminal_shell_menu_open {
                let mut menu = div()
                    .flex()
                    .flex_col()
                    .min_w(px(144.0))
                    .max_w(px(360.0))
                    .p(px(4.0))
                    .rounded(px(radius::LG))
                    .bg(p.specific_menu)
                    .shadow_lg();
                if let Some(error) = self.terminal_error.clone() {
                    menu = menu
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .h(px(34.0))
                                .px(px(8.0))
                                .rounded(px(radius::MD))
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(p.alias_label_primary)
                                .opacity(0.4)
                                .child(div().flex_1().min_w_0().child(truncated(terminal_copy(
                                    cx,
                                    "failed",
                                    &[("message", &error)],
                                )))),
                        )
                        .child(
                            div()
                                .id("terminal-shell-retry")
                                .flex()
                                .items_center()
                                .h(px(34.0))
                                .px(px(8.0))
                                .rounded(px(radius::MD))
                                .cursor_pointer()
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .hover(|style| style.bg(p.alias_interactive_bg_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.request_terminal_shells(cx);
                                    cx.notify();
                                }))
                                .child(terminal_copy(cx, "retry", &[])),
                        );
                } else if self.terminal_shells_requested {
                    menu = menu.child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(34.0))
                            .px(px(8.0))
                            .rounded(px(radius::MD))
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_tertiary)
                            .opacity(0.4)
                            .child(terminal_copy(cx, "shellLoading", &[])),
                    );
                } else if self.terminal_shells.is_empty() {
                    menu = menu.child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(34.0))
                            .px(px(8.0))
                            .rounded(px(radius::MD))
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_tertiary)
                            .opacity(0.4)
                            .child(terminal_copy(cx, "shellEmpty", &[])),
                    );
                } else {
                    for shell in self.terminal_shells.clone() {
                        let path = shell.path.clone();
                        let selected =
                            self.terminal_selected_shell.as_deref() == Some(shell.path.as_str());
                        menu = menu.child(
                            div()
                                .id(SharedString::from(format!("terminal-shell-{}", shell.name)))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .h(px(34.0))
                                .px(px(8.0))
                                .rounded(px(radius::MD))
                                .cursor_pointer()
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(p.alias_label_primary)
                                .hover(|style| style.bg(p.alias_interactive_bg_hover))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.terminal_selected_shell = Some(path.clone());
                                    this.close_terminal_shell_menu();
                                    this.open_terminal(Some(path.clone()), window, cx);
                                }))
                                .child(div().flex_1().min_w_0().child(truncated(shell.name)))
                                .child(div().flex_none().size(px(14.0)).when(selected, |this| {
                                    this.child(icon("check-outline").size(14.0))
                                })),
                        );
                    }
                }
                shell_anchor = shell_anchor.child(gpui::deferred(
                    div()
                        .id("terminal-shell-menu")
                        .absolute()
                        .top(relative(1.0))
                        .right_0()
                        .mt(px(4.0))
                        .child(menu)
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.close_terminal_shell_menu();
                            cx.notify();
                        })),
                ));
            }
            let title_row = div()
                .flex()
                .items_center()
                .min_w_0()
                .gap(px(4.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_size(px(14.0))
                        .line_height(px(19.6))
                        .text_color(p.alias_label_primary)
                        .truncate()
                        .child(terminal_entry_title.clone()),
                )
                .child(shell_anchor);

            let card_text = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(3.0))
                .child(title_row)
                .child(
                    div()
                        .text_size(px(11.0))
                        .line_height(px(15.4))
                        .text_color(p.alias_label_tertiary)
                        .truncate()
                        .child(description),
                );
            let shortcut_modifier = if platform == Platform::MacOs {
                "⌃"
            } else {
                "Ctrl"
            };
            let files_shortcut_keys: Vec<&str> = if platform == Platform::MacOs {
                vec!["⌥", "⌘", "P"]
            } else {
                vec!["Ctrl", "Alt", "P"]
            };
            if !self
                .right_unpinned_guide_entries
                .contains("files:workspace")
            {
                guide = guide.child(
                    div()
                        .id("guide-entry-files-workspace")
                        .flex()
                        .items_center()
                        .gap(px(14.0))
                        .w(px(380.0))
                        .max_w_full()
                        .min_h(px(56.0))
                        .px(px(20.0))
                        .py(px(14.0))
                        .overflow_hidden()
                        .rounded(px(radius::XL))
                        .border(px(0.5))
                        .border_color(p.alias_border_l3)
                        .bg(p.alias_bg_layer_1)
                        .cursor_pointer()
                        .hover(|style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_files_page();
                            this.sync_workspace_watch(cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex_none()
                                .w(px(26.0))
                                .h(px(26.0))
                                .items_center()
                                .justify_center()
                                .child(inline_svg(GUIDE_FILES_ARTWORK_SVG, 26.0)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .line_height(px(19.6))
                                        .text_color(p.alias_label_primary)
                                        .truncate()
                                        .child(files_copy(cx, "guide.title", &[])),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .line_height(px(15.4))
                                        .text_color(p.alias_label_tertiary)
                                        .truncate()
                                        .child(files_copy(cx, "guide.description", &[])),
                                ),
                        )
                        .child(render_shortcut_keys(&files_shortcut_keys, false, cx)),
                );
            }
            guide = guide.child(
                div()
                    .id("terminal-guide-entry")
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .w(px(380.0))
                    .max_w_full()
                    .min_h(px(56.0))
                    .px(px(20.0))
                    .py(px(14.0))
                    .overflow_hidden()
                    .rounded(px(radius::XL))
                    .border(px(0.5))
                    .border_color(p.alias_border_l3)
                    .bg(p.alias_bg_layer_1)
                    .cursor_pointer()
                    .hover(|style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_terminal(None, window, cx);
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w(px(26.0))
                            .h(px(26.0))
                            .items_center()
                            .justify_center()
                            .child(inline_svg(TERMINAL_ARTWORK_SVG, 26.0)),
                    )
                    .child(card_text)
                    .child(render_shortcut_keys(&[shortcut_modifier, "`"], false, cx)),
            );
            let mut more_card = div()
                .id("guide-entry-more-tools")
                .relative()
                .flex()
                .items_center()
                .gap(px(14.0))
                .w(px(380.0))
                .max_w_full()
                .min_h(px(56.0))
                .px(px(20.0))
                .py(px(14.0))
                .overflow_hidden()
                .rounded(px(radius::XL))
                .border(px(0.5))
                .border_color(p.alias_border_l3)
                .bg(if self.right_more_menu_open {
                    p.alias_interactive_bg_hover
                } else {
                    p.alias_bg_layer_1
                })
                .cursor_pointer()
                .hover(|style| style.bg(p.alias_interactive_bg_hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.right_more_menu_open = !this.right_more_menu_open;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_none()
                        .w(px(26.0))
                        .h(px(26.0))
                        .items_center()
                        .justify_center()
                        .child(inline_svg(GUIDE_MORE_ARTWORK_SVG, 22.0)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .line_height(px(19.6))
                                .text_color(p.alias_label_primary)
                                .truncate()
                                .child(sidebar_copy(cx, "tab.guide.more", &[])),
                        ),
                );
            if self.right_more_menu_open {
                let menu_entries: [SidebarMenuEntry<'_>; 0] = [];
                let shell = cx.entity();
                let menu_action: entry_customization::MenuAction =
                    Rc::new(move |_, action, window, cx| {
                        let _ = shell.update(cx, |this, cx| {
                            this.right_more_menu_open = false;
                            match action {
                                entry_customization::Action::Open(id) => {
                                    if id.starts_with("terminal:") {
                                        this.open_terminal(None, window, cx);
                                    } else if id.starts_with("browser:") {
                                        this.open_browser_page();
                                    }
                                }
                                entry_customization::Action::Pin(id) => {
                                    this.right_unpinned_guide_entries.remove(id);
                                }
                                entry_customization::Action::Browse => {
                                    this.sidebar_state
                                        .select_panel(sidebar_shell::FIXED_PANEL_ID);
                                }
                                entry_customization::Action::Create => {
                                    this.start_rightbar_creator_draft(cx);
                                }
                            }
                            cx.notify();
                        });
                    });
                let secondary_ink = p.alias_label_secondary;
                let entry_icon = move |request: EntryIconRequest<'_>| {
                    icon("plugin-pinwheel-outline")
                        .size(request.size as f32)
                        .color(secondary_ink)
                        .into_any_element()
                };
                let content = entry_customization::menu_content(
                    EntryRegion::Rightbar,
                    &menu_entries,
                    true,
                    cx.global::<Catalog>().locale(),
                    &entry_icon,
                    menu_action,
                    cx,
                );
                more_card = more_card.child(gpui::deferred(
                    div()
                        .id("right-guide-more-menu")
                        .absolute()
                        .top(relative(1.0))
                        .right_0()
                        .mt(px(4.0))
                        .child(
                            div()
                                .min_w(px(380.0))
                                .max_w(px(480.0))
                                .p(px(4.0))
                                .rounded(px(radius::LG))
                                .bg(p.specific_menu)
                                .shadow_lg()
                                .child(content),
                        )
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.right_more_menu_open = false;
                            cx.notify();
                        })),
                ));
            }
            guide = guide.child(more_card);
            // Oracle `.guide::after`: a collapsible tenth-height trailing
            // basis lifts the centred capsule chain by five percent of the pane.
            guide = guide.child(div().flex_shrink().h(relative(0.10)));
            body = body.child(guide);
        }

        let mut surface = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(p.alias_bg_base)
            .border_l(px(0.5))
            .border_color(p.alias_border_l4)
            .text_color(p.alias_label_primary)
            .text_size(px(13.0))
            .child(strip)
            .child(body);
        if self.right_tab_drag.is_some() && !floating {
            surface = surface
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(38.0))
                        .bottom_0()
                        .bg(p.alias_bg_base)
                        .opacity(0.72),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(38.0))
                        .bottom_0()
                        .w(relative(0.5))
                        .p(px(8.0))
                        .pr(px(4.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .h_full()
                                .items_center()
                                .justify_center()
                                .gap(px(8.0))
                                .p(px(12.0))
                                .rounded(px(radius::LG))
                                .border(px(1.5))
                                .border_dashed()
                                .border_color(p.alias_border_l2)
                                .text_color(p.alias_label_tertiary)
                                .child(icon("compare-split-outline").size(20.0))
                                .child(sidebar_copy(cx, "dock.drop.left", &[])),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .right_0()
                        .top(px(38.0))
                        .bottom_0()
                        .w(relative(0.5))
                        .p(px(8.0))
                        .pl(px(4.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .h_full()
                                .items_center()
                                .justify_center()
                                .gap(px(8.0))
                                .p(px(12.0))
                                .rounded(px(radius::LG))
                                .border(px(1.5))
                                .border_dashed()
                                .border_color(p.alias_border_l2)
                                .text_color(p.alias_label_tertiary)
                                .child(icon("compare-split-outline").size(20.0))
                                .child(sidebar_copy(cx, "dock.drop.right", &[])),
                        ),
                );
        }
        if let Some(file_menu) = self.file_context_menu.clone() {
            #[derive(Clone, Copy)]
            enum FileMenuAction {
                OpenInSidebar,
                OpenInFloat,
                OpenExternal,
                Reveal,
                CopyPath,
            }

            let locale = cx.global::<Catalog>().locale();
            let reveal_label = open_in_app_message(locale, "menu.finder");
            let mut items: Vec<(usize, String, FileMenuAction)> = if file_menu.directory {
                vec![
                    (0, reveal_label, FileMenuAction::Reveal),
                    (
                        1,
                        open_in_app_message(locale, "menu.copyDirectoryPath"),
                        FileMenuAction::CopyPath,
                    ),
                ]
            } else {
                vec![
                    (
                        0,
                        open_in_app_message(locale, "menu.openInSidebar"),
                        FileMenuAction::OpenInSidebar,
                    ),
                    (
                        1,
                        open_in_app_message(locale, "menu.openInFloat"),
                        FileMenuAction::OpenInFloat,
                    ),
                    (2, reveal_label, FileMenuAction::Reveal),
                    (
                        3,
                        open_in_app_message(locale, "menu.defaultApp"),
                        FileMenuAction::OpenExternal,
                    ),
                    (
                        4,
                        open_in_app_message(locale, "menu.copyPath"),
                        FileMenuAction::CopyPath,
                    ),
                ]
            };
            let mut menu = div()
                .id("workspace-file-context-menu")
                .flex()
                .flex_col()
                .min_w(px(160.0))
                .p(px(4.0))
                .rounded(px(6.0))
                .border(px(0.5))
                .border_color(p.alias_border_l2)
                .bg(p.alias_bg_layer_2)
                .shadow_lg();
            for (index, label, action) in items {
                let menu_path = file_menu.path.clone();
                let directory = file_menu.directory;
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!("file-menu-item-{index}")))
                        .h(px(28.0))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.file_context_menu = None;
                            match action {
                                FileMenuAction::OpenInSidebar => {
                                    if !directory {
                                        this.open_workspace_file_preview(menu_path.clone(), cx);
                                    }
                                }
                                FileMenuAction::OpenInFloat => {
                                    if !directory {
                                        let key =
                                            this.open_workspace_file_preview(menu_path.clone(), cx);
                                        let _ = float_tab(&mut this.terminal_sidebar.layout, &key);
                                        this.terminal_sidebar.layout.revision += 1;
                                    }
                                }
                                FileMenuAction::OpenExternal => {
                                    this.spawn_open_workspace_path(
                                        &menu_path,
                                        OpenTargetOperation::Default,
                                        cx,
                                    );
                                }
                                FileMenuAction::Reveal => {
                                    this.spawn_open_workspace_path(
                                        &menu_path,
                                        OpenTargetOperation::Reveal,
                                        cx,
                                    );
                                }
                                FileMenuAction::CopyPath => {
                                    if let Some(backend) = &this.workspace
                                        && let Ok(path) = backend.absolute_child(&menu_path)
                                    {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            path.display().to_string(),
                                        ));
                                    }
                                }
                            }
                            cx.notify();
                        }))
                        .child(label),
                );
            }
            surface = surface.child(deferred(
                anchored()
                    .position(point(px(file_menu.x), px(file_menu.y)))
                    .snap_to_window_with_margin(px(12.0))
                    .child(menu),
            ));
        }
        if let Some(menu_key) = self.right_tab_menu.clone()
            && pane.tabs.iter().any(|tab| occurrence_key(tab) == menu_key)
        {
            let keys: Vec<String> = pane.tabs.iter().map(occurrence_key).collect();
            let position = keys.iter().position(|key| key == &menu_key).unwrap_or(0);
            let other_keys: Vec<String> = keys
                .iter()
                .filter(|key| **key != menu_key)
                .cloned()
                .collect();
            let right_keys: Vec<String> = keys.iter().skip(position + 1).cloned().collect();
            let close_target = menu_key.clone();
            let close_enabled = self.right_tab_closeable(&menu_key);
            let mut menu = div()
                .id("right-dock-tab-menu")
                .absolute()
                .top(px(38.0))
                .left(px(8.0))
                .flex()
                .flex_col()
                .min_w(px(96.0))
                .p(px(4.0))
                .rounded(px(6.0))
                .border(px(0.5))
                .border_color(p.alias_border_l2)
                .bg(p.alias_bg_layer_2)
                .shadow_lg()
                .child(
                    div()
                        .id("right-tab-menu-close")
                        .h(px(28.0))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .when(!close_enabled, |this| {
                            this.opacity(0.45).cursor(CursorStyle::Arrow)
                        })
                        .hover(move |style| {
                            if close_enabled {
                                style.bg(p.alias_interactive_bg_hover)
                            } else {
                                style
                            }
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.right_tab_menu = None;
                            if close_enabled {
                                this.close_terminal_tab(&close_target);
                            }
                            cx.notify();
                        }))
                        .child(sidebar_copy(cx, "menu.close", &[])),
                )
                .child(
                    div()
                        .id("right-tab-menu-close-others")
                        .h(px(28.0))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.right_tab_menu = None;
                            for key in other_keys.clone() {
                                if this.right_tab_closeable(&key) {
                                    this.close_terminal_tab(&key);
                                }
                            }
                            cx.notify();
                        }))
                        .child(sidebar_copy(cx, "menu.closeOthers", &[])),
                );
            if !right_keys.is_empty() {
                menu = menu.child(
                    div()
                        .id("right-tab-menu-close-right")
                        .h(px(28.0))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.right_tab_menu = None;
                            for key in right_keys.clone() {
                                if this.right_tab_closeable(&key) {
                                    this.close_terminal_tab(&key);
                                }
                            }
                            cx.notify();
                        }))
                        .child(sidebar_copy(cx, "menu.closeRight", &[])),
                );
            }
            surface = surface.child(menu);
        }
        surface.into_any_element()
    }

    fn cycle_locale(&mut self, cx: &mut Context<Self>) {
        let current = cx.global::<Catalog>().locale();
        let index = Locale::ALL.iter().position(|l| *l == current).unwrap_or(0);
        let next = Locale::ALL[(index + 1) % Locale::ALL.len()];
        cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(next));
        let lifecycle = self.notification_client.lifecycle.clone();
        cx.spawn(async move |_, _| locale_changed(&lifecycle, next.code()).await)
            .detach();
        self.persist_setting("locale", "preference", json!(next.code()));
        cx.notify();
    }

    fn settings_rows(&self, cx: &App) -> Rc<Vec<SettingsSectionRow>> {
        let locale = cx.global::<Catalog>().locale();
        let rows = self.settings_sections.rows(locale);
        if rows
            .iter()
            .any(|row| row.id.as_str() == "remote-connection")
        {
            return rows;
        }
        let mut combined = rows.as_ref().clone();
        combined.push(SettingsSectionRow {
            id: "remote-connection".into(),
            order: 25,
            label: remote_connection::remote_connection_copy(locale.code(), "title").into(),
        });
        combined.sort_by_key(|row| row.order);
        Rc::new(combined)
    }

    fn drain_remote_connection_clipboard(&mut self, cx: &mut Context<Self>) {
        while let Ok((text, done)) = self.remote_connection_clipboard_receiver.try_recv() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            let _ = done.send(true);
        }
    }

    fn ensure_remote_connection_probe(&mut self, cx: &mut Context<Self>) {
        self.drain_remote_connection_clipboard(cx);
        if self.remote_connection_available || self.remote_connection_probe_started {
            return;
        }
        self.remote_connection_probe_started = true;
        let bridge = self.host_bridge.clone();
        cx.spawn(async move |entity, cx| {
            let result = remote_connection_call_raw(
                &bridge,
                "remoteConnection/status",
                json!({ "id": null }),
            )
            .await;
            let _ = entity.update(cx, |this, cx| {
                this.finish_remote_connection_probe(result, cx);
            });
        })
        .detach();
    }

    fn finish_remote_connection_probe(
        &mut self,
        result: Result<Value, HostRpcError>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(_) => {
                self.remote_connection_available = true;
                self.create_remote_connection_composition();
            }
            Err(error) if remote_connection_method_missing(&error) => {
                // The oracle mounts the generated facade before it knows whether the
                // Host exports the method; endpoint absence must therefore settle as
                // the panel's load-failure state rather than a perpetual spinner.
                self.remote_connection_available = true;
                self.create_remote_connection_composition();
            }
            Err(error)
                if !error.code.starts_with("gateway/") && !error.code.starts_with("transport/") =>
            {
                // A feature business error still proves that the composed endpoint exists.
                self.remote_connection_available = true;
                self.create_remote_connection_composition();
            }
            Err(_) => {
                // Host startup/transport failure is not evidence of absence; retry on next open.
                self.remote_connection_probe_started = false;
            }
        }
        if self.remote_connection.is_some()
            && self.settings_state.active_id.as_deref() == Some("remote-connection")
        {
            self.activate_remote_connection_settings(cx);
        }
        cx.notify();
    }

    fn create_remote_connection_composition(&mut self) {
        if self.remote_connection.is_some() {
            return;
        }
        let remote = NativeRemoteConnectionRemote::new(self.host_bridge.clone());
        let remotes = remote_connection::RemoteConnectionRemotes {
            connection: remote.clone(),
            login_link: remote.clone(),
            pairing_decisions: remote.clone(),
            pairing_requests: remote,
        };
        let clipboard = NativeClipboardWriter::new(self.remote_connection_clipboard_sender.clone());
        // Native GPUI owns the browser-feature face here; true enables the oracle's
        // login-address invalidation wiring while browser-only slot registration remains absent.
        let composition = RemoteConnectionComposition::new(remotes, clipboard, true);
        composition.activate_pairing_approval();
        let mut unsubscribe: Vec<Box<dyn Fn() + Send + Sync>> = Vec::new();
        macro_rules! observe_remote_store {
            ($store:expr) => {{
                let store = ($store).clone();
                let events = Arc::new(std::sync::Mutex::new(self.host_events.clone()));
                unsubscribe.push(store.subscribe(Box::new(move || {
                    if let Ok(events) = events.lock() {
                        let _ = events.send(HostEvent {
                            method: "remoteConnection/changed",
                            result: Ok(json!(true)),
                        });
                    }
                })));
            }};
        }
        observe_remote_store!(composition.connection.store);
        observe_remote_store!(composition.login_link.store);
        observe_remote_store!(composition.approval.state);
        self._remote_connection_unsubscribers = unsubscribe;
        self.remote_connection = Some(composition);
    }

    fn activate_remote_connection_settings(&mut self, cx: &mut Context<Self>) {
        self.ensure_remote_connection_probe(cx);
        let Some(composition) = self.remote_connection.clone() else {
            return;
        };
        composition.activate_pairing_approval();
        let initial = {
            let state = composition.connection.store.get_snapshot();
            state.deployment.is_none() && state.phase == RemoteConnectionPhase::Loading
        };
        if initial {
            let connection = composition.connection.clone();
            self.runtime_handle
                .spawn(async move { connection.load().await });
        }
        let inactive = self
            .remote_connection_pairing_task
            .as_ref()
            .map(|task| task.is_finished())
            .unwrap_or(true);
        if inactive {
            let mut stream = composition.pairing_requests.open();
            let pairing = self.remote_connection_pairing.clone();
            let events = self.host_events.clone();
            self.remote_connection_pairing_task = Some(self.runtime_handle.spawn(async move {
                while let Some(outcome) = stream.next().await {
                    *pairing.lock().expect("pairing projection poisoned") = Some(outcome);
                    let _ = events.send(HostEvent {
                        method: "remoteConnection/changed",
                        result: Ok(json!(true)),
                    });
                }
            }));
        }
    }

    fn leave_remote_connection_settings(&mut self) {
        if let Some(composition) = &self.remote_connection {
            composition.settings_leave();
        }
        if let Some(task) = self.remote_connection_pairing_task.take() {
            task.abort();
        }
        *self
            .remote_connection_pairing
            .lock()
            .expect("pairing projection poisoned") = None;
    }

    fn settings_row(
        &self,
        title: impl Into<SharedString>,
        description: Option<SharedString>,
        control: Option<gpui::AnyElement>,
        cx: &App,
    ) -> Div {
        let p = cx.theme().palette;
        // Shared settings row text (Language/Permission/Upload rows): 4px
        // title-description rhythm and a 48px wide-row gutter before control.
        let mut text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(4.0))
            .pr(px(48.0))
            .child(
                truncated(title.into())
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .text_color(p.alias_label_primary),
            );
        if let Some(description) = description {
            text = text.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .child(description),
            );
        }
        let mut row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24.0))
            .py(px(16.0))
            .border_b(px(0.5))
            .border_color(p.alias_border_l2)
            .child(text);
        if let Some(control) = control {
            row = row.child(control);
        }
        row
    }

    fn settings_button(
        &self,
        id: &'static str,
        label: SharedString,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = cx.theme().palette;
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .h(px(36.0))
            .px(px(14.0))
            .gap(px(12.0))
            .rounded(px(radius::MD))
            .bg(p.alias_bg_module_platform)
            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
            .cursor_pointer()
            .text_size(px(14.0))
            .line_height(px(22.0))
            .text_color(p.alias_label_primary)
            .child(label)
            .child(icon("chevron-down-outline").size(16.0))
            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
            .into_any_element()
    }

    fn remote_settings_button(
        &self,
        id: impl Into<gpui::ElementId>,
        label: SharedString,
        enabled: bool,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = cx.theme().palette;
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .min_w(px(72.0))
            .h(px(30.0))
            .px(px(10.0))
            .rounded(px(radius::MD))
            .bg(p.alias_bg_module_platform)
            .hover(move |s| {
                if enabled {
                    s.bg(p.alias_interactive_bg_hover)
                } else {
                    s
                }
            })
            .cursor_pointer()
            .text_size(px(12.0))
            .text_color(if enabled {
                p.alias_label_primary
            } else {
                p.alias_label_tertiary
            })
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| {
                if enabled {
                    on_click(this, window, cx)
                }
            }))
            .into_any_element()
    }

    fn remote_connection_settings_body(&mut self, cx: &mut Context<Self>) -> Div {
        self.drain_remote_connection_clipboard(cx);
        let locale = cx.global::<Catalog>().locale();
        let language = locale.code();
        let t = |key: &str| remote_connection::remote_connection_copy(language, key);
        let p = cx.theme().palette;
        let mut error_fill = p.alias_state_error_primary;
        error_fill.a = 0.1;
        let mut caution_stroke = p.alias_state_warn_primary;
        caution_stroke.a = 0.4;
        let mut section = div().flex().flex_col().w_full().gap(px(12.0)).child(
            div()
                .text_size(px(16.0))
                .line_height(px(24.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(t("title")),
        );
        let Some(composition) = self.remote_connection.clone() else {
            return div().flex().flex_col().w_full().gap(px(12.0)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_h(px(160.0))
                    .child(state_dot(
                        StateDotState::Ongoing,
                        Some(20.0),
                        StateDotAppearance::Dot,
                        false,
                        "remote-connection-loading",
                        cx,
                    )),
            );
        };

        let connection_state = composition.connection.store.get_snapshot();
        let link_state = composition.login_link.store.get_snapshot();
        let approval_state = composition.approval.state.get_snapshot();
        if remote_connection::section_initial_loading(&connection_state) {
            return div().flex().flex_col().w_full().gap(px(12.0)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_h(px(160.0))
                    .child(state_dot(
                        StateDotState::Ongoing,
                        Some(20.0),
                        StateDotAppearance::Dot,
                        false,
                        "remote-connection-initial-loading",
                        cx,
                    )),
            );
        }
        {
            let notice =
                remote_connection::connection_notice(&connection_state, |key| t(key).to_owned());
            let access_card_top_margin = matches!(notice, ConnectionNoticeModel::Description);
            match notice {
                ConnectionNoticeModel::Hidden => {}
                ConnectionNoticeModel::Description => {
                    section = section.child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(p.alias_label_tertiary)
                            .child(t("addressDescription")),
                    );
                }
                ConnectionNoticeModel::Caution { message, steps } => {
                    let mut caution_body = div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .min_w_0()
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .text_color(p.alias_label_primary)
                        .child(message);
                    for step in steps {
                        caution_body = caution_body.child(step);
                    }
                    section = section.child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(8.0))
                            .p(px(12.0))
                            .rounded(px(radius::LG))
                            .border(px(0.5))
                            .border_color(caution_stroke)
                            .bg(p.alias_state_warn_tertiary)
                            .child(
                                div()
                                    .flex_none()
                                    .mt(px(2.0))
                                    .text_color(p.alias_state_warn_primary)
                                    .child(icon("warning-outline").size(16.0)),
                            )
                            .child(caution_body),
                    );
                }
            }

            let access = remote_connection::access_address_card(&connection_state, &link_state);
            let mut access_card = div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .when(access_card_top_margin, |this| this.mt(px(12.0)))
                .p(px(16.0))
                .rounded(px(radius::XL))
                .border(px(0.5))
                .border_color(p.alias_border_l4)
                .bg(p.alias_bg_layer_2)
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary)
                        .child(t("addressTitle")),
                );
            if !connection_state
                .deployment
                .as_ref()
                .is_some_and(|deployment| deployment.available())
                && let Some(error) = access.error
            {
                let key = match error {
                    RemoteConnectionFailure::LoadFailed => "loadFailed",
                    RemoteConnectionFailure::CreateFailed => "createFailed",
                    RemoteConnectionFailure::CancelFailed => "cancelFailed",
                    RemoteConnectionFailure::StatusFailed => "statusFailed",
                };
                access_card = access_card
                    .child(
                        div()
                            .px(px(12.0))
                            .py(px(10.0))
                            .rounded(px(radius::MD))
                            .bg(error_fill)
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_state_error_primary)
                            .child(t(key)),
                    )
                    .child(self.remote_settings_button(
                        "remote-connection-access-retry",
                        t("retry").into(),
                        true,
                        |this, _, _| {
                            if let Some(composition) = this.remote_connection.clone() {
                                let connection = composition.connection.clone();
                                let link = composition.login_link.clone();
                                this.runtime_handle.spawn(async move {
                                    connection.load().await;
                                    link.load().await;
                                });
                            }
                        },
                        cx,
                    ));
            }
            if let Some(displayed_url) = access.displayed_url.clone() {
                let copy = self.remote_settings_button(
                    "remote-connection-copy-link",
                    t("copyLink").into(),
                    !access.copy_disabled,
                    |this, _, _| {
                        if let Some(composition) = this.remote_connection.clone() {
                            let link = composition.login_link.clone();
                            this.runtime_handle.spawn(async move { link.copy().await });
                        }
                    },
                    cx,
                );
                access_card = access_card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h(px(28.0))
                                .items_center()
                                .px(px(10.0))
                                .rounded(px(radius::SM))
                                .border(px(0.5))
                                .border_color(p.alias_border_l2)
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(p.alias_label_primary)
                                .child(truncated(displayed_url)),
                        )
                        .child(copy),
                );
            }
            if access.show_credential_warning {
                access_card = access_card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .p(px(10.0))
                        .rounded(px(radius::MD))
                        .bg(p.alias_bg_layer_2)
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_state_warn_primary)
                        .child(t("linkWarningTitle"))
                        .child(t("linkWarning"))
                        .when(access.http, |this| this.child(t("httpWarning"))),
                );
            }
            section = section.child(access_card);

            let available = connection_state
                .deployment
                .as_ref()
                .is_some_and(|deployment| deployment.available());
            if available {
                let qr = remote_connection::qr_login_card(&connection_state);
                let generate_label = if qr.regenerate {
                    t("regenerate")
                } else {
                    t("generate")
                };
                let generate = self.remote_settings_button(
                    "remote-connection-generate",
                    generate_label.into(),
                    !qr.busy,
                    |this, _, _| {
                        if let Some(composition) = this.remote_connection.clone() {
                            let connection = composition.connection.clone();
                            this.runtime_handle
                                .spawn(async move { connection.create().await });
                        }
                    },
                    cx,
                );
                let mut actions = div().flex().items_center().gap(px(8.0)).child(generate);
                if qr.show_cancel {
                    actions = actions.child(self.remote_settings_button(
                        "remote-connection-cancel",
                        t("cancel").into(),
                        !qr.busy,
                        |this, _, _| {
                            if let Some(composition) = this.remote_connection.clone() {
                                let connection = composition.connection.clone();
                                this.runtime_handle
                                    .spawn(async move { connection.cancel().await });
                            }
                        },
                        cx,
                    ));
                }
                let mut qr_card = div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .p(px(16.0))
                    .rounded(px(radius::XL))
                    .border(px(0.5))
                    .border_color(p.alias_border_l4)
                    .bg(p.alias_bg_layer_2)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(22.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.alias_label_primary)
                                    .child(t("qrTitle")),
                            )
                            .child(actions),
                    );
                if qr.show_qr_body {
                    let mut body = div().flex().flex_col().gap(px(12.0));
                    if let Some(url) = qr.visible_ticket_url.clone() {
                        body = body.child(
                            div()
                                .p(px(8.0))
                                .rounded(px(radius::MD))
                                .bg(gpui::white())
                                .child(remote_qr_element(&url, gpui::black(), gpui::white())),
                        );
                    }
                    if qr.busy {
                        let key = match qr.progress_label.unwrap_or(RemoteConnectionPhase::Loading)
                        {
                            RemoteConnectionPhase::Creating => "creating",
                            RemoteConnectionPhase::Cancelling => "cancelling",
                            _ => "loading",
                        };
                        body = body.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(p.alias_label_secondary)
                                .child(t(key)),
                        );
                    }
                    if qr.show_details {
                        body = body.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(p.alias_label_secondary)
                                .child(
                                    t("expires")
                                        .replace("{seconds}", &qr.remaining_seconds.to_string()),
                                ),
                        );
                        body = body.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .p(px(10.0))
                                .rounded(px(radius::MD))
                                .bg(p.alias_bg_layer_2)
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .text_color(p.alias_state_warn_primary)
                                .child(t("warningTitle"))
                                .child(t("warning"))
                                .when(qr.http, |this| this.child(t("httpWarning"))),
                        );
                    }
                    if qr.expired_notice {
                        body = body.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(p.alias_state_error_primary)
                                .child(t("expired")),
                        );
                    }
                    if let Some(settled) = qr.settled_notice {
                        let key = match settled {
                            RemoteConnectionPhase::Used => "used",
                            _ => "replaced",
                        };
                        body = body.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(p.alias_label_secondary)
                                .child(t(key)),
                        );
                    }
                    if let Some(error) = qr.error {
                        let key = match error {
                            RemoteConnectionFailure::LoadFailed => "loadFailed",
                            RemoteConnectionFailure::CreateFailed => "createFailed",
                            RemoteConnectionFailure::CancelFailed => "cancelFailed",
                            RemoteConnectionFailure::StatusFailed => "statusFailed",
                        };
                        body = body.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(p.alias_state_error_primary)
                                .child(t(key)),
                        );
                    }
                    if qr.show_retry {
                        body = body.child(self.remote_settings_button(
                            "remote-connection-retry",
                            t("retry").into(),
                            true,
                            |this, _, _| {
                                if let Some(composition) = this.remote_connection.clone() {
                                    let connection = composition.connection.clone();
                                    let link = composition.login_link.clone();
                                    this.runtime_handle.spawn(async move {
                                        connection.load().await;
                                        link.load().await;
                                    });
                                }
                            },
                            cx,
                        ));
                    }
                    qr_card = qr_card.child(body);
                }
                section = section.child(qr_card);
            }
        }

        if approval_state.available {
            let pairing_outcome = self
                .remote_connection_pairing
                .lock()
                .expect("pairing projection poisoned")
                .clone();
            let mut pairing_card = div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .p(px(16.0))
                .rounded(px(radius::XL))
                .border(px(0.5))
                .border_color(p.alias_border_l4)
                .bg(p.alias_bg_layer_2)
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary)
                        .child(t("pairing.title")),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .text_color(p.alias_label_secondary)
                        .child(t("pairing.description")),
                );
            match pairing_outcome {
                None => {
                    pairing_card = pairing_card.child(
                        div().flex().justify_center().py(px(16.0)).child(state_dot(
                            StateDotState::Ongoing,
                            None,
                            StateDotAppearance::Dot,
                            false,
                            "remote-pairing-loading",
                            cx,
                        )),
                    );
                }
                Some(RemoteOutcome::Err { .. }) => {
                    pairing_card = pairing_card
                        .child(
                            div()
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(p.alias_state_error_primary)
                                .child(t("pairing.readFailed")),
                        )
                        .child(self.remote_settings_button(
                            "remote-pairing-retry",
                            t("pairing.retry").into(),
                            true,
                            |this, _, cx| {
                                if let Some(task) = this.remote_connection_pairing_task.take() {
                                    task.abort();
                                }
                                *this
                                    .remote_connection_pairing
                                    .lock()
                                    .expect("pairing projection poisoned") = None;
                                this.activate_remote_connection_settings(cx);
                            },
                            cx,
                        ));
                }
                Some(RemoteOutcome::Ok { value }) => {
                    if !value.requests.is_empty() {
                        pairing_card = pairing_card.child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .text_color(p.alias_state_warn_primary)
                                .child(t("pairing.permission")),
                        );
                    }
                    for request in value.requests.iter().take(64) {
                        let id = request.id.clone();
                        let approve = self.remote_settings_button(
                            SharedString::from(format!("remote-pairing-approve-{id}")),
                            t("pairing.approve").into(),
                            !approval_state.busy,
                            move |this, _, _| {
                                if let Some(composition) = this.remote_connection.clone() {
                                    let approval = composition.approval.clone();
                                    let id = id.clone();
                                    this.runtime_handle.spawn(async move {
                                        approval.decide(id, PairingDecision::Allow).await;
                                    });
                                }
                            },
                            cx,
                        );
                        let id = request.id.clone();
                        let deny = self.remote_settings_button(
                            SharedString::from(format!("remote-pairing-deny-{id}")),
                            t("pairing.deny").into(),
                            !approval_state.busy,
                            move |this, _, _| {
                                if let Some(composition) = this.remote_connection.clone() {
                                    let approval = composition.approval.clone();
                                    let id = id.clone();
                                    this.runtime_handle.spawn(async move {
                                        approval.decide(id, PairingDecision::Deny).await;
                                    });
                                }
                            },
                            cx,
                        );
                        let code = if request.code.chars().count() > 4 {
                            let prefix: String = request.code.chars().take(4).collect();
                            let rest: String = request.code.chars().skip(4).collect();
                            format!("{prefix} {rest}")
                        } else {
                            request.code.clone()
                        };
                        pairing_card = pairing_card.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
                                .py(px(8.0))
                                .border_t(px(0.5))
                                .border_color(p.alias_border_l2)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(3.0))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .text_color(p.alias_label_primary)
                                                .child(format!("{}: {code}", t("pairing.code"))),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(p.alias_label_tertiary)
                                                .child(format!(
                                                    "{}: {}",
                                                    t("pairing.sourceIp"),
                                                    request.source_ip.clone().unwrap_or_else(
                                                        || t("pairing.sourceIpUnknown").into()
                                                    )
                                                )),
                                        ),
                                )
                                .child(div().flex().gap(px(8.0)).child(approve).child(deny)),
                        );
                    }
                }
            }
            section = section.child(pairing_card);
        }
        section
    }

    fn models_settings_body(&mut self, cx: &mut Context<Self>) -> Div {
        self.ensure_models_loaded(cx);
        div().w_full().child(self.models_section.clone())
    }

    fn general_settings_body(&mut self, cx: &mut Context<Self>) -> Div {
        let locale = cx.global::<Catalog>().locale();
        let p = cx.theme().palette;
        let mut col = div().flex().flex_col().w_full();

        let language_label = match locale {
            Locale::Zh => "中文",
            Locale::En => "English",
            Locale::Ja => "日本語",
            Locale::Es => "Español",
            Locale::Fr => "Français",
            Locale::De => "Deutsch",
            Locale::Ru => "Русский",
            Locale::Pt => "Português",
        };
        let language_title = match locale {
            Locale::Zh => "语言",
            Locale::Ja => "言語",
            Locale::Es => "Idioma",
            Locale::Fr => "Langue",
            Locale::De => "Sprache",
            Locale::Ru => "Язык",
            Locale::Pt => "Idioma",
            Locale::En => "Language",
        };
        if self.settings_loading {
            col = col.child(
                div()
                    .py(px(8.0))
                    .text_size(px(13.0))
                    .text_color(p.alias_label_secondary)
                    .child(cx.t(ns::COMMON, "loading")),
            );
        }
        if self.settings_error.is_some() {
            col = col.child(
                div()
                    .py(px(8.0))
                    .text_size(px(13.0))
                    .text_color(p.alias_state_error_primary)
                    .child(cx.t(ns::COMMON, "load.failed")),
            );
        }

        let permission_unavailable =
            self.settings_descriptor_ready && !self.settings_values.contains_key("permission");
        if !permission_unavailable {
            col = col.child(self.permission_picker.clone());
            let mut permission_error = self
                .permission_descriptor_error
                .clone()
                .or_else(|| self.permission_directory.failure().cloned())
                .or_else(|| self.permission_error.clone());
            if permission_error.is_none()
                && let Some(catalog) = self.permission_directory.value()
            {
                let configured = self
                    .setting("permission", "defaultPreset")
                    .and_then(Value::as_str);
                let revision = self
                    .settings_values
                    .get("permission")
                    .and_then(|namespace| namespace.get("revision"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                if catalog
                    .default_choices(configured, revision, self.settings_writable)
                    .is_err()
                {
                    permission_error =
                        Some("permission catalog does not advertise its current default".into());
                }
            }
            if let Some(error) = permission_error {
                col = col.child(
                    div()
                        .py(px(6.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_tertiary)
                        .child(Self::bounded_text(&error, 240)),
                );
            }
        }

        let menu_open = self.language_menu_open;
        let mut language_control = div().relative().flex_none().child(
            div()
                .id("settings-language-selector")
                .flex()
                .items_center()
                .gap(px(12.0))
                .h(px(36.0))
                .px(px(14.0))
                .rounded(px(radius::MD))
                .bg(p.alias_bg_module_platform)
                .hover(|style| style.bg(p.alias_interactive_bg_hover))
                .cursor_pointer()
                .text_size(px(14.0))
                .line_height(px(22.0))
                .text_color(p.alias_label_primary)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.language_menu_open = !this.language_menu_open;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .child(language_label)
                .child(
                    icon("chevron-down-outline")
                        .size(16.0)
                        .color(p.alias_label_primary),
                ),
        );
        if menu_open {
            language_control = language_control.child(
                div()
                    .absolute()
                    .top(px(40.0))
                    .right(px(0.0))
                    .min_w(px(144.0))
                    .p(px(4.0))
                    .rounded(px(dsh_ui_prelude::metrics::radius::LG))
                    .bg(p.menu_surface_fill)
                    .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
                    .flex()
                    .flex_col()
                    .children(
                        [
                            Locale::Zh,
                            Locale::En,
                            Locale::Ja,
                            Locale::Es,
                            Locale::Fr,
                            Locale::De,
                            Locale::Ru,
                            Locale::Pt,
                        ]
                        .into_iter()
                        .map(|option| {
                            let selected = option == locale;
                            div()
                                .id(SharedString::from(format!(
                                    "settings-language-option-{}",
                                    option.code()
                                )))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .min_h(px(34.0))
                                .py(px(6.0))
                                .px(px(8.0))
                                .rounded(px(dsh_ui_prelude::metrics::radius::MD))
                                .cursor_pointer()
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(p.alias_label_primary)
                                .hover(|style| style.bg(p.alias_interactive_bg_hover))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        if this.settings_writable {
                                            this.select_locale(option, cx);
                                        }
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(div().flex_1().min_w_0().child(option.endonym()))
                                .when(selected, |check| {
                                    check.child(
                                        icon("check-outline")
                                            .size(14.0)
                                            .color(p.alias_label_primary),
                                    )
                                })
                        }),
                    ),
            );
        }
        col = col
            .child(self.settings_row(
                language_title,
                None,
                Some(language_control.into_any_element()),
                cx,
            ))
            .child(self.appearance_row.clone())
            .child(self.font_settings_group.clone())
            .child(self.transcript_settings.clone());

        let dev_title = settings_shell::copy(locale, "developerTools.title");
        let dev_description = settings_shell::copy(locale, "developerTools.description");
        let toggle_label = if self.developer_tools {
            cx.t(ns::COMMON, "close")
        } else {
            cx.t(ns::COMMON, "ok")
        };
        let enabled = self.developer_tools;
        col = col.child(
            self.settings_row(
                dev_title,
                Some(dev_description.into()),
                Some(
                    switch_visual(enabled, cx)
                        .id("settings-developer-tools")
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.handle_settings_gesture(
                                settings_shell::Gesture::ToggleDeveloperTools(!enabled),
                                window,
                                cx,
                            );
                        }))
                        .into_any_element(),
                ),
                cx,
            ),
        );
        let _ = toggle_label;

        let shortcut_keys = self
            .shortcut_system
            .registry
            .catalog()
            .into_iter()
            .find(|row| row.id.0 == "shortcuts.open")
            .map_or_else(Vec::new, |row| row.keys);
        let mut shortcut_row = shortcut_ui::settings_row(
            shortcut_ui::copy_message(locale, "settings"),
            shortcut_ui::copy_message(locale, "description"),
            shortcut_ui::copy_message(locale, "view"),
            &shortcut_keys,
            p,
            cx.listener(|this, _, window, cx| this.open_shortcut_reference(window, cx)),
        );
        if !shortcut_keys.is_empty() {
            let label = shortcut_ui::copy_message(locale, "global-hint").to_owned();
            let keys = shortcut_keys.clone();
            shortcut_row = shortcut_row.tooltip(move |_, cx| {
                cx.new(|_| ShortcutTooltip {
                    label: label.clone().into(),
                    keys: keys.clone(),
                })
                .into()
            });
        }
        col = col.child(shortcut_row);

        let link_opening = self
            .setting("ui-chat", "linkOpening")
            .and_then(Value::as_str)
            .and_then(LinkOpening::parse)
            .unwrap_or_default();
        let link_label = chat_t(
            locale,
            match link_opening {
                LinkOpening::Sidebar => "settings.links.sidebar",
                LinkOpening::NewTab => "settings.links.newTab",
            },
        );
        col = col.child(self.settings_row(
            chat_t(locale, "settings.links.title"),
            Some(chat_t(locale, "settings.links.description").into()),
            Some(self.settings_button(
                "settings-link-opening",
                link_label.into(),
                |this, _, cx| {
                    let current = this
                        .setting("ui-chat", "linkOpening")
                        .and_then(Value::as_str)
                        .and_then(LinkOpening::parse)
                        .unwrap_or_default();
                    let next = match current {
                        LinkOpening::Sidebar => LinkOpening::NewTab,
                        LinkOpening::NewTab => LinkOpening::Sidebar,
                    };
                    this.persist_setting("ui-chat", "linkOpening", json!(next.as_str()));
                    cx.notify();
                },
                cx,
            )),
            cx,
        ));

        col = col.child(self.enter_behavior_row.clone());

        let performance = self
            .setting("ui-chat", "performanceUsage")
            .and_then(Value::as_str)
            .and_then(PerformanceUsageMode::parse)
            .unwrap_or_default();
        let performance_label = chat_t(
            locale,
            match performance {
                PerformanceUsageMode::Compact => "settings.performance.compact",
                PerformanceUsageMode::Detailed => "settings.performance.detailed",
            },
        );
        col = col.child(self.settings_row(
            chat_t(locale, "settings.performance.title"),
            Some(chat_t(locale, "settings.performance.description").into()),
            Some(self.settings_button(
                "settings-performance-usage",
                performance_label.into(),
                |this, _, cx| {
                    let current = this
                        .setting("ui-chat", "performanceUsage")
                        .and_then(Value::as_str)
                        .and_then(PerformanceUsageMode::parse)
                        .unwrap_or_default();
                    let next = match current {
                        PerformanceUsageMode::Compact => PerformanceUsageMode::Detailed,
                        PerformanceUsageMode::Detailed => PerformanceUsageMode::Compact,
                    };
                    this.persist_setting("ui-chat", "performanceUsage", json!(next.as_str()));
                    cx.notify();
                },
                cx,
            )),
            cx,
        ));

        // Oracle `configForms.whileServed` lifetimes: each feature row exists
        // only while the Host serves its owning settings namespace, so a
        // composition without the owner plugin shows no trace of the row.
        if self.settings_served.contains("action-cards") {
            col = col.child(
                self.settings_row(
                    action_cards_copy(locale, "settings.title")
                        .unwrap_or("Personalized recommendations"),
                    Some(
                        action_cards_copy(locale, "settings.description")
                            .unwrap_or("")
                            .into(),
                    ),
                    Some(
                        switch_visual(self.action_cards_enabled, cx)
                            .id("settings-action-cards")
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let enabled = !this.action_cards_enabled;
                                this.action_cards_enabled = enabled;
                                this.persist_setting("action-cards", "enabled", json!(enabled));
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                    cx,
                ),
            );
        }

        if self.settings_served.contains("session-log-deepseek") {
            col = col.child(
                self.settings_row(
                    session_log_copy(locale, "title").unwrap_or("Session log"),
                    Some(session_log_copy(locale, "description").unwrap_or("").into()),
                    Some(
                        switch_visual(self.session_log_upload, cx)
                            .id("settings-session-log-upload")
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let enabled = !this.session_log_upload;
                                this.session_log_upload = enabled;
                                this.persist_setting(
                                    "session-log-deepseek",
                                    "enabled",
                                    json!(enabled),
                                );
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                    cx,
                ),
            );
        }

        let channel_snapshot = self.settings_desktop_channel.snapshot().clone();
        col = col.child(desktop_shell::views::render_desktop_channel_row(
            &channel_snapshot,
            self.desktop_channel_menu_open,
            locale,
            &self.settings_dispatch,
            cx,
        ));

        if let Some(version) = client_build_version() {
            col = col.child(desktop_shell::views::render_current_version_row(
                version, locale, cx,
            ));
        }
        col
    }

    fn simple_settings_body(&self, active: &str, cx: &mut Context<Self>) -> Div {
        let locale = cx.global::<Catalog>().locale();
        let p = cx.theme().palette;
        let title: SharedString = match active {
            "account" => account_copy(locale, "signedOut")
                .unwrap_or("Not signed in")
                .into(),
            "models" => ModelsCopy::current(cx).text("title").into(),
            "agent-presets" => AgentPresetCopy::new(locale).t("sectionIntro"),
            "plugins" => plugin_copy(locale.code(), "manager.title", &[]).into(),
            _ => active.to_string().into(),
        };
        let detail: SharedString = match active {
            "account" => account_copy(locale, "profileUnavailable")
                .unwrap_or("Account details are not available yet.")
                .into(),
            "models" => ModelsCopy::current(cx).text("intro").into(),
            "agent-presets" => AgentPresetCopy::new(locale).t("sectionIntro"),
            "plugins" => plugin_copy(locale.code(), "manager.search.placeholder", &[]).into(),
            _ => "".into(),
        };
        let mut body = div().flex().flex_col().gap(px(12.0)).w_full().child(
            div()
                .text_size(px(15.0))
                .line_height(px(22.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(title),
        );
        if !detail.is_empty() {
            body = body.child(
                div()
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(p.alias_label_secondary)
                    .child(detail),
            );
        }
        if active == "plugins" {
            let preset_roster = Self::agent_preset_roster_view_state(
                &self.agent_preset_roster_controller.store.snapshot(),
            );
            let preset_copy = AgentPresetCopy::new(locale);
            let shell = cx.entity();
            let close_settings = self.settings_dispatch.clone();
            let start_creator = Rc::new(move |window: &mut Window, cx: &mut App| {
                close_settings(settings_shell::Gesture::Close, window, cx);
                let _ = shell.update(cx, |this, cx| {
                    this.start_creator_session(cx);
                });
            }) as dsh_client_ui_agent_preset::units::u154a::Action;
            let dismiss = Rc::new(|_: &mut Window, _: &mut App| {})
                as dsh_client_ui_agent_preset::units::u154a::Action;
            body = body.child(agent_preset_create_plugin_menu_item(
                &preset_roster,
                &preset_copy,
                dismiss,
                start_creator,
                cx,
            ));
            if let Some(bundles) = &self.plugin_bundles {
                if let Some(bundles) = bundles.as_array() {
                    for bundle in bundles {
                        let name = bundle.get("name").and_then(Value::as_str).unwrap_or("");
                        let description = bundle
                            .get("description")
                            .and_then(Value::as_str)
                            .or_else(|| {
                                bundle
                                    .pointer("/meta/description/english")
                                    .and_then(Value::as_str)
                            });
                        let enabled = bundle
                            .get("enabled")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        body =
                            body.child(
                                self.settings_row(
                                    SharedString::from(name.to_owned()),
                                    description.map(|text| SharedString::from(text.to_owned())),
                                    Some(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(if enabled {
                                                p.alias_brand_primary
                                            } else {
                                                p.alias_label_tertiary
                                            })
                                            .child(
                                                icon(if enabled {
                                                    "check-outline"
                                                } else {
                                                    "close-outline"
                                                })
                                                .size(14.0)
                                                .color(if enabled {
                                                    p.alias_brand_primary
                                                } else {
                                                    p.alias_label_tertiary
                                                }),
                                            )
                                            .into_any_element(),
                                    ),
                                    cx,
                                ),
                            );
                    }
                }
            }
        }
        if active == "agent-presets" {
            if let Some(roster) = &self.agent_presets {
                if let Some(presets) = roster.get("presets").and_then(Value::as_array) {
                    for preset in presets {
                        let id = preset.get("id").and_then(Value::as_str).unwrap_or("");
                        let copy = AgentPresetCopy::new(locale);
                        let builtin = match id {
                            "standard" => Some(copy.t("presetStandardName")),
                            "ptc" => Some(copy.t("presetPtcName")),
                            "minimal" => Some(copy.t("presetMinimalName")),
                            "cordis" => Some(copy.t("presetCordisName")),
                            _ => None,
                        };
                        let name = builtin.unwrap_or_else(|| {
                            SharedString::from(
                                preset
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or(id)
                                    .to_owned(),
                            )
                        });
                        let description = preset
                            .get("description")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                            .unwrap_or_else(|| copy.t("noDescription").to_string());
                        let mut row = self.settings_row(name, Some(description.into()), None, cx);
                        if preset.get("broken").and_then(Value::as_str).is_some() {
                            row = row.child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(p.alias_state_error_primary)
                                    .child(copy.t("brokenBadge")),
                            );
                        }
                        body = body.child(row);
                    }
                }
            } else {
                body = body.child(
                    div()
                        .text_color(p.alias_label_secondary)
                        .child(cx.t(ns::COMMON, "loading")),
                );
            }
        }
        body
    }

    fn agent_presets_settings_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let state =
            Self::agent_preset_view_state(&self.agent_preset_section_controller.store().snapshot());
        self.agent_preset_section.update(cx, |view, cx| {
            view.update(state, self.developer_tools, window, cx);
        });
        self.agent_preset_section.clone().into_any_element()
    }

    fn settings_section_body(
        &mut self,
        active: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(active) = active else {
            return div().into_any_element();
        };
        let registry = self.settings_sections.clone();
        registry
            .render_in_context(active, self, window, cx)
            .unwrap_or_else(|| div().into_any_element())
    }

    fn workspace_panel(
        &self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let action_button = |id: &'static str, label: &'static str, enabled: bool| {
            div()
                .id(id)
                .px(px(7.0))
                .py(px(3.0))
                .rounded(px(radius::SM))
                .bg(if enabled {
                    p.specific_selector
                } else {
                    p.alias_bg_base
                })
                .text_color(if enabled {
                    p.alias_label_primary
                } else {
                    p.alias_label_tertiary
                })
                .text_size(px(11.0))
                .line_height(px(16.0))
                .cursor_pointer()
                .child(label)
        };
        let toolbar = div()
            .flex()
            .flex_wrap()
            .gap(px(4.0))
            .px(px(8.0))
            .pb(px(6.0))
            .child(
                action_button("workspace-refresh", "Refresh", true)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_workspace(cx))),
            )
            .child(
                action_button("workspace-reveal", "Reveal", true).on_click(cx.listener(
                    |this, _, _, cx| this.spawn_open_selected(OpenTargetOperation::Reveal, cx),
                )),
            );
        let status = self
            .workspace_error
            .as_ref()
            .map(|message| (message.clone(), p.alias_state_warn_label))
            .or_else(|| {
                self.workspace_status
                    .as_ref()
                    .map(|message| (message.clone(), p.alias_label_secondary))
            })
            .map(|(message, color)| {
                div()
                    .px(px(8.0))
                    .pb(px(4.0))
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_color(color)
                    .child(truncated(SharedString::from(message)))
            });
        let navigator = div()
            .flex_none()
            .h(px(250.0))
            .border_b_1()
            .border_color(p.alias_border_l2)
            .child(self.files_navigator.clone());
        let preview = div()
            .flex_1()
            .min_h_0()
            .child(self.document_preview.clone());
        let open_row = div()
            .flex_none()
            .px(px(8.0))
            .py(px(5.0))
            .border_b_1()
            .border_color(p.alias_border_l2)
            .child(self.open_target.clone());
        div()
            .flex()
            .flex_col()
            .w(px(width))
            .h_full()
            .border_l_1()
            .border_color(p.alias_border_l2)
            .bg(p.alias_bg_layer_1)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(42.0))
                    .px(px(10.0))
                    .border_b_1()
                    .border_color(p.alias_border_l2)
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_primary)
                            .child(self.workspace.as_ref().map_or_else(
                                || SharedString::from("Workspace files"),
                                |workspace| SharedString::from(workspace.root_title()),
                            )),
                    )
                    .child(
                        div()
                            .id("workspace-close")
                            .cursor_pointer()
                            .px(px(5.0))
                            .text_color(p.alias_label_secondary)
                            .child("×")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.files_open = false;
                                this.sync_workspace_watch(cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(toolbar)
            .children(status)
            .child(navigator)
            .child(open_row)
            .child(preview)
            .child(
                div()
                    .flex_none()
                    .px(px(8.0))
                    .py(px(4.0))
                    .text_size(px(10.0))
                    .text_color(p.alias_label_tertiary)
                    .child(if self.workspace_truncated {
                        "Listing/search truncated; narrow the query."
                    } else {
                        ""
                    }),
            )
    }

    fn composer_attachment_slot(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let attachments = self.composer_attachments();
        let native_attachments = self.composer_attachments.clone();
        if attachments.is_empty() && native_attachments.is_empty() && self.composer_claim.is_none()
        {
            return None;
        }
        let language = cx.global::<Catalog>().locale().code().to_owned();
        let locale = cx.global::<Catalog>().locale();
        let limits = self.current_composer_image_limits(cx);
        let mut items = Vec::with_capacity(attachments.len() + native_attachments.len());
        let mut projection_key = String::new();
        for attachment in &attachments {
            let id = attachment.id().to_owned();
            let name = attachment.file().name.clone();
            let upload = self.composer_uploads.get(&id);
            projection_key.push_str(&id);
            projection_key.push(':');
            match upload {
                Some(DraftFileUpload::Uploading { loaded, total }) => {
                    projection_key.push_str(&format!("u{loaded}/{total:?};"))
                }
                Some(DraftFileUpload::Ready { receipt_id, .. }) => {
                    projection_key.push_str(&format!("r{receipt_id};"))
                }
                Some(DraftFileUpload::Error { message, reason }) => {
                    projection_key.push_str(&format!("e{message}/{reason:?};"))
                }
                None => projection_key.push_str("n;"),
            }
            let upload_state = match upload {
                Some(DraftFileUpload::Uploading { loaded, total }) => {
                    Upload::Loading(total.and_then(|total| {
                        (total > 0).then_some((*loaded as f32 / total as f32).clamp(0.0, 1.0))
                    }))
                }
                Some(DraftFileUpload::Ready { .. }) => Upload::Ready,
                Some(DraftFileUpload::Error { reason, .. }) => Upload::Failed {
                    retryable: !attachment.is_image() || reason.is_none(),
                },
                None if attachment.is_image() => Upload::Ready,
                None => Upload::Loading(None),
            };
            let refusal = match upload {
                Some(DraftFileUpload::Error {
                    reason: Some(reason),
                    ..
                }) if attachment.is_image() => Some(
                    dsh_client_ui_conversation::units::u119c::input_bar::attachment_error_text(
                        &language, reason, limits,
                    ),
                ),
                _ => None,
            };
            let mut item = match attachment {
                ComposerAttachment::Image(image) => {
                    let source =
                        gpui::ImageFormat::from_mime_type(&image.file.media_type).map(|format| {
                            gpui::ImageSource::Image(Arc::new(gpui::Image::from_bytes(
                                format,
                                image.file.bytes.clone(),
                            )))
                        });
                    if let Some(source) = source {
                        let mut item = Attachment::image(
                            id.clone(),
                            name.clone(),
                            source.clone(),
                            source,
                            upload_state,
                        );
                        item.width = image.width;
                        item.height = image.height;
                        item
                    } else {
                        Attachment::file(
                            id.clone(),
                            name.clone(),
                            image.file.bytes.len() as f64,
                            upload_state,
                        )
                    }
                }
                ComposerAttachment::File(file) => Attachment::file(
                    id.clone(),
                    name.clone(),
                    file.file.bytes.len() as f64,
                    upload_state,
                ),
            };
            item.refusal = refusal;
            items.push(item);
        }
        for attachment in &native_attachments {
            projection_key.push_str(&format!(
                "native{}:{:?}/{:?}/{:?}/{:?};",
                attachment.id,
                attachment.receipt_id,
                attachment.uploading,
                attachment.progress,
                attachment.failure
            ));
            let upload_state = attachment.upload_state();
            let mut item = if attachment.image {
                let source = gpui::ImageSource::from(attachment.path.clone());
                let mut item = Attachment::image(
                    attachment.id.clone(),
                    attachment.name.clone(),
                    source.clone(),
                    source,
                    upload_state,
                );
                item.bytes = Some(attachment.bytes as f64);
                item
            } else {
                Attachment::file(
                    attachment.id.clone(),
                    attachment.name.clone(),
                    attachment.bytes as f64,
                    upload_state,
                )
            };
            item.refusal = None;
            items.push(item);
        }
        let native_accepting =
            self.runtime.read(cx).active_session_id.is_some() && self.host_bridge.backend.is_some();
        let accepting = (!self.composer_upload_denied && self.composer_controller.is_some())
            || native_accepting;
        let drop_limits = limits.map(|limits| {
            (
                limits.max_images_per_message,
                dsh_client_ui_conversation::units::u119c::input_bar::image_size_text(
                    limits.max_image_bytes,
                ),
            )
        });
        projection_key.push_str(&format!("|{accepting}|{drop_limits:?}|{}", locale.code()));
        if projection_key != self.composer_attachment_projection_key {
            self.composer_attachment_projection_key = projection_key;
            self.composer_attachment_view.update(cx, |view, cx| {
                view.project(items, locale, accepting, drop_limits, window, cx);
            });
        }

        let mut rail = div()
            .id("composer-attachments")
            .flex()
            .items_center()
            .gap(px(6.0))
            .pb(px(6.0));
        if let Some(claim) = &self.composer_claim {
            rail = rail.child(command_chip(
                &CommandChipProps {
                    token: format!("/{}", claim.name),
                },
                cx,
            ));
        }
        if !attachments.is_empty() || !native_attachments.is_empty() {
            rail = rail.child(self.composer_attachment_view.clone());
        }
        Some(rail.into_any_element())
    }

    fn composer(
        &mut self,
        hero: bool,
        column: f32,
        transcript: &BrowserTranscriptSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let performance_mode = self
            .setting("ui-chat", "performanceUsage")
            .and_then(Value::as_str)
            .and_then(PerformanceUsageMode::parse)
            .unwrap_or_default();
        if self.composer_stats_mode != performance_mode {
            self.composer_stats_mode = performance_mode;
            self.composer_stats_open = ComposerStatsOpen::default();
        }
        let locale = cx.global::<Catalog>().locale();
        let language = locale.code();
        self.ensure_command_catalog(cx);
        self.ensure_composer_file_lifecycle(cx);
        self.pump_composer_uploads();
        self.ensure_skill_catalog(cx);
        self.reconcile_composer_attachment_session(cx);
        let composer_attachment_count = self.composer_attachments.len();
        let composer_uploads_pending = self.composer_uploads_pending();
        let draft = self.composer_draft_text(cx);
        self.sync_composer_claim(&draft, cx);
        let attachments = self.composer_attachments();
        let uploads_pending =
            dsh_client_ui_conversation::units::u119c::input_bar::draft_uploads_pending(
                &attachments,
                &self.composer_uploads,
            );
        let uploads_held_text =
            dsh_client_ui_conversation::units::u119c::input_bar::uploads_held_text(
                language,
                &attachments,
                &self.composer_uploads,
                self.current_composer_image_limits(cx),
            );
        let caret = self.composer.read(cx).editor().read(cx).draft().caret();
        let trigger_hit = detect_trigger(
            &draft,
            caret,
            TriggerGuard {
                tier: GuardTier::Plain,
            },
        );
        if let Some(hit) = &trigger_hit {
            self.ensure_reference_menu(hit, cx);
        } else {
            self.reference_menu.replace(None);
            self.reference_menu_highlight = 0;
            self.reference_menu_dismissed = None;
            self.reference_menu_drilled = None;
            self.command_menu_dismissed = None;
        }
        let reference_trigger_open = trigger_hit.as_ref().is_some_and(|hit| {
            hit.trigger == dsh_client_ui_input_trigger::units::u141b::TriggerChar::At
        }) && self.reference_menu.borrow().is_some();
        let command_menu_dismissed = trigger_hit.as_ref().is_some_and(|hit| {
            self.command_menu_dismissed
                .as_ref()
                .is_some_and(|(start, query)| {
                    *start == hit.span.start && hit.query.starts_with(query)
                })
        });
        let slash_trigger_open = !command_menu_dismissed
            && trigger_hit.as_ref().is_some_and(|hit| {
                hit.trigger == dsh_client_ui_input_trigger::units::u141b::TriggerChar::Slash
            })
            && self
                .runtime
                .read(cx)
                .active_session_id
                .as_ref()
                .is_some_and(|session_id| {
                    let key = session_id.as_str();
                    self.command_catalog_loading.contains(key)
                        || self.skill_catalog_loading.contains(key)
                        || self
                            .command_catalog
                            .get(key)
                            .is_some_and(|commands| !commands.is_empty())
                        || self
                            .skill_catalog
                            .get(key)
                            .is_some_and(|skills| !skills.is_empty())
                });
        let (
            projections,
            session_present,
            running,
            subagent,
            removed,
            open_state,
            pending_submissions,
            queue_len,
            pending_human_input,
            retryable_failure,
            plan_active,
            has_goal,
        ) = {
            let runtime = self.runtime.read(cx);
            let session_facts = runtime.session.as_ref().map(|session| {
                let snapshot = session.snapshot();
                let inbox = session
                    .projections
                    .get("inbox")
                    .map(|inbox| decode_inbox_projection(&inbox));
                let plan_active = session
                    .projections
                    .get("plan")
                    .and_then(|plan| {
                        let active = plan.get("active").and_then(Value::as_bool)?;
                        let pending = plan
                            .get("pending")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        Some(if pending { !active } else { active })
                    })
                    .unwrap_or(false);
                (
                    snapshot.running,
                    snapshot.subagent,
                    snapshot.removed,
                    Some(snapshot.open_state),
                    !snapshot.pending_submissions.is_empty(),
                    inbox.as_ref().map_or(0, |inbox| inbox.next_turn.len()),
                    inbox.as_ref().is_some_and(|inbox| {
                        inbox.next_step.iter().any(HubQueuedMessage::is_user_source)
                    }),
                    session
                        .projections
                        .get("conversationContinuation")
                        .is_some(),
                    plan_active,
                    session
                        .projections
                        .get("goal")
                        .is_some_and(|goal| !goal.is_null()),
                )
            });
            match session_facts {
                Some((
                    running,
                    subagent,
                    removed,
                    open_state,
                    submission_pending,
                    queue_len,
                    pending_human_input,
                    retryable_failure,
                    plan_active,
                    has_goal,
                )) => (
                    runtime.composer_projections,
                    true,
                    running,
                    subagent,
                    removed,
                    open_state,
                    submission_pending,
                    queue_len,
                    pending_human_input,
                    retryable_failure,
                    plan_active,
                    has_goal,
                ),
                None => (
                    runtime.composer_projections,
                    false,
                    false,
                    None,
                    false,
                    None,
                    false,
                    0,
                    false,
                    false,
                    false,
                    false,
                ),
            }
        };
        let continuable_subagent = subagent
            .as_ref()
            .is_some_and(|address| address.mode == api::SubagentMode::Continuable);
        let stats: WindowStats = projections
            .session_stats
            .map(Into::into)
            .unwrap_or_else(|| derive_stats_from_browser_rows(&transcript.rows));
        let activity = (!hero && session_present)
            .then(|| activity_pill_model(stats, performance_mode, locale))
            .flatten();
        let usage = (!hero && session_present)
            .then(|| usage_pill_model(projections.token_usage.as_ref(), performance_mode, locale))
            .flatten();
        let placeholder_key = match self.composer_placeholder_mode {
            ComposerPlaceholderMode::Hero => "placeholder.hero",
            ComposerPlaceholderMode::Session => "placeholder.default",
        };
        let command_claim = if draft.starts_with('/') {
            self.runtime
                .read(cx)
                .active_session_id
                .as_ref()
                .and_then(|session_id| self.command_catalog.get(session_id.as_str()))
                .and_then(|commands| {
                    commands.iter().find_map(|command| {
                        let input = command.input.as_ref()?;
                        let shown = if matches!(
                            command.name.as_str(),
                            "goal" | "plan" | "feedback" | "compact" | "permission" | "export"
                        ) {
                            cx.t("command", &format!("token.{}", command.name))
                                .to_string()
                        } else {
                            command.name.clone()
                        };
                        let token = format!("/{shown} ");
                        draft.starts_with(&token).then(|| CommandClaim {
                            name: command.name.clone(),
                            token,
                            hint: Some(input.hint.clone()),
                            attachments: input.attachments.then_some(true),
                        })
                    })
                })
        } else {
            None
        };
        let facts = InputBarFacts {
            live_input: session_present,
            live_keyboard: session_present,
            live_actions: session_present,
            draft: draft.clone(),
            draft_rev: 0,
            attachment_count: attachments.len() + composer_attachment_count,
            queue_len,
            phase: if self.composer_submitting {
                InputPhase::Sending
            } else if command_claim.is_some() {
                InputPhase::Claimed
            } else {
                InputPhase::Plain
            },
            claim: command_claim,
            inert: !session_present,
            blocked: false,
            removed,
            running,
            retryable_failure,
            retry_available: false,
            pending_human_input,
            history_open: open_state == Some(api::OpenState::Open),
            submission_pending: pending_submissions,
            subagent: subagent.is_some(),
            continuable_subagent,
            plan_active,
            has_goal,
            command_menu_open: slash_trigger_open || reference_trigger_open,
            enter_claimed: (slash_trigger_open
                && !self.command_menu_candidates.borrow().is_empty()
                && self.command_menu_highlight < self.command_menu_candidates.borrow().len())
                || self.reference_menu.borrow().as_ref().is_some_and(|menu| {
                    !menu.loading
                        && !menu.rows.is_empty()
                        && self.reference_menu_highlight < menu.rows.len()
                }),
            busy_enter: busy_enter_preference(self.setting("ui-conversation", "busyEnter")),
            workspace_trigger_available: true,
            workspace_picker_open: self.workspace_picker_open,
            prompt_denied: false,
            cancel_denied: false,
            upload_denied: self.composer_upload_denied
                || !session_present
                || (subagent.is_some() && !continuable_subagent),
            file_intake_available: session_present
                && (!subagent.is_some() || continuable_subagent)
                && (self.composer_controller.is_some() || self.host_bridge.backend.is_some()),
            uploads_pending: uploads_pending || composer_uploads_pending,
            uploads_held_text: if uploads_pending {
                uploads_held_text.into()
            } else {
                cx.t(ns::CONVERSATION, "file.stillUploading")
            },
            notice: None,
            toast: None,
            owner_placeholder: Some(cx.t(ns::CONVERSATION, placeholder_key)),
            session_present,
            column_width: column,
            user_width: None,
            activity_expanded: false,
            context_pressure: projections.context_pressure,
            context_breakdown: projections.context_breakdown,
        };
        let composer_decision = derive_input_bar(&facts);
        if composer_decision.editable {
            let key = self
                .runtime
                .read(cx)
                .active_session_id
                .as_ref()
                .map(|session_id| session_id.as_str().to_owned())
                .unwrap_or_else(|| "session".to_owned());
            if self.composer_focus_key.as_deref() != Some(key.as_str()) {
                self.composer_focus_key = Some(key);
                let focus = self.composer.read(cx).editor().read(cx).focus_handle(cx);
                window.defer(cx, move |window, _| focus.focus(window));
            }
        } else {
            self.composer_focus_key = None;
        }
        let permission_current = self.permission_session_current(cx);
        self.project_permission_session_picker(composer_decision.locked, cx);
        self.project_model_picker(composer_decision.locked, cx);
        let permission_seat = self.permission_session_picker.clone();
        let model_seat = self.model_picker.clone();
        let attachment_seat = self.composer_attachment_view.clone();
        let command_menu = if reference_trigger_open {
            self.reference_menu
                .borrow()
                .clone()
                .map(|menu| self.reference_menu_overlay(menu, cx.entity(), cx))
        } else if !command_menu_dismissed {
            trigger_hit
                .filter(|hit| {
                    hit.trigger == dsh_client_ui_input_trigger::units::u141b::TriggerChar::Slash
                })
                .and_then(|hit| {
                    let session_id = self.runtime.read(cx).active_session_id.clone()?;
                    let key = session_id.as_str();
                    let loading = self.command_catalog_loading.contains(key)
                        || self.skill_catalog_loading.contains(key);
                    let mut commands = self.command_catalog.get(key).cloned().unwrap_or_default();
                    if let Some(skills) = self.skill_catalog.get(key) {
                        for skill in skills {
                            if commands.iter().any(|command| command.name == skill.name) {
                                continue;
                            }
                            let description = if skill.model_invocable {
                                skill.description.clone()
                            } else {
                                format!(
                                    "{} · {}",
                                    skill_message(locale, SkillKey::UserOnly),
                                    skill.description
                                )
                            };
                            commands.push(NativeCommandDescriptor {
                                definition_id: None,
                                name: skill.name.clone(),
                                description,
                                input: Some(NativeCommandInputDescriptor {
                                    hint: String::new(),
                                    attachments: false,
                                }),
                            });
                        }
                    }
                    if !loading && commands.is_empty() {
                        return None;
                    }
                    Some(self.command_menu_overlay(hit, commands, loading, cx.entity(), cx))
                })
        } else {
            None
        };
        let command_menu = Rc::new(RefCell::new(command_menu));
        let attachment_slot = Rc::new(RefCell::new(self.composer_attachment_slot(window, cx)));
        let stats_renderer = stats_pills_dock_slot_renderer(
            activity,
            usage,
            self.composer_stats_open,
            self.composer_stats_dispatch.clone(),
        );
        self.composer.update(cx, |bar, cx| {
            bar.update(
                InputBarProps {
                    facts,
                    variant: if hero {
                        InputBarVariant::Hero
                    } else {
                        InputBarVariant::Docked
                    },
                    language: language.into(),
                    render_slot: Some(Box::new(move |slot, locked, viewport, cx| {
                        if slot == InputBarSlot::Overlay && !locked {
                            if let Some(menu) = command_menu.borrow_mut().take() {
                                return Some(menu);
                            }
                        }
                        if slot == InputBarSlot::Attachments {
                            if let Some(rail) = attachment_slot.borrow_mut().take() {
                                return Some(rail);
                            }
                        }
                        if slot == InputBarSlot::Permission && permission_current.is_some() {
                            return Some(permission_seat.clone().into_any_element());
                        }
                        if slot == InputBarSlot::Model {
                            return Some(model_seat.clone().into_any_element());
                        }
                        stats_renderer(slot, locked, viewport, cx)
                    })),
                },
                cx,
            );
        });
        self.composer.clone()
    }

    fn terminal_header_button(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let p = cx.theme().palette;
        let label = terminal_copy(cx, "title", &[]);
        div()
            .id("conversation-terminal-toggle")
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .tooltip(move |_, cx| cx.new(|_| Tooltip(label.clone())).into())
            .on_click(
                cx.listener(|this, _, window, cx| {
                    this.toggle_terminal(&ToggleTerminal, window, cx)
                }),
            )
            .child(icon("code-outline").size(16.0).color(p.alias_label_primary))
            .into_any_element()
    }

    fn main_panel(&self, panel_id: &str, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        match panel_id {
            "plugins" => Some(self.plugin_manager_surface.clone().into_any_element()),
            "schedules" => {
                let locale = cx.global::<Catalog>().locale();
                let copy = TaskManagerCopy::new(locale);
                let dispatch: dsh_client_ui_schedule::units::u149a::TaskManagerDispatch =
                    Rc::new(|_, _, _| {});
                let list = render_task_manager_list(
                    &[],
                    StatusFilter::All,
                    "",
                    true,
                    None,
                    false,
                    chrono::Utc::now().timestamp_millis(),
                    locale.code(),
                    "local",
                    &dispatch,
                    &copy,
                    cx,
                );
                Some(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .bg(cx.theme().palette.alias_bg_base)
                        .child(list)
                        .into_any_element(),
                )
            }
            _ => None,
        }
    }

    fn conversation(
        &mut self,
        column: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let platform = theme.platform;
        let typography = theme.typography.clone();
        let terminal_header_button = self.terminal_header_button(cx);
        let (
            snapshot,
            runtime_error,
            turn_statuses,
            turn_tail_rows,
            session_running,
            running_turn_start_ms,
            compaction_session,
            session_connected,
            session_present,
            live_session_blank,
            live_awaiting_first_turn,
            live_prompt_attempted,
            live_open_state,
            selected_session_blank,
        ) = {
            let runtime_state = self.runtime.read(cx);
            (
                runtime_state.snapshot(),
                runtime_state.error.clone(),
                runtime_state.turn_statuses.clone(),
                runtime_state.turn_tail_rows.clone(),
                runtime_state
                    .session
                    .as_ref()
                    .map(|session| session.snapshot().running)
                    .unwrap_or(false),
                runtime_state.running_turn_start_ms,
                runtime_state.active_session_id.clone(),
                runtime_state.session_client.is_some() && runtime_state.sessions.is_some(),
                runtime_state.active_session_id.is_some(),
                runtime_state
                    .session
                    .as_ref()
                    .map(|session| session.snapshot().blank),
                runtime_state
                    .session
                    .as_ref()
                    .map(|session| session.snapshot().awaiting_first_turn),
                runtime_state
                    .session
                    .as_ref()
                    .map(|session| session.snapshot().prompt_attempted),
                runtime_state
                    .session
                    .as_ref()
                    .map(|session| session.snapshot().open_state),
                runtime_state.active_session_blank,
            )
        };
        let workflow_nodes = self.central_engine.view_nodes("chat");
        let shell_phase = conversation_shell_phase(
            session_present,
            live_session_blank,
            live_awaiting_first_turn,
            live_prompt_attempted,
            session_running,
            live_open_state,
            live_open_state.is_none() && runtime_error.is_none(),
            selected_session_blank,
            !snapshot.rows.is_empty() || !workflow_nodes.is_empty(),
        );
        let blank = shell_phase == ConversationShellPhase::Hero;
        let desired_placeholder_mode = composer_placeholder_mode(
            session_present,
            live_session_blank,
            live_open_state,
            selected_session_blank,
            !snapshot.rows.is_empty(),
        );
        self.composer_placeholder_mode = desired_placeholder_mode;
        let agent_preset_session = self.sync_agent_preset_current_session(cx);
        let seat_state = Self::agent_preset_seat_view_state(
            &self.agent_preset_seat_controller.store().snapshot(),
        );
        let seat_developer_tools = *self.agent_preset_developer_tools.snapshot();
        self.agent_preset_seat.update(cx, |view, cx| {
            view.update(seat_state, seat_developer_tools, window, cx);
        });
        let agent_preset_roster = Self::agent_preset_roster_view_state(
            &self.agent_preset_roster_controller.store.snapshot(),
        );
        let agent_preset_copy = AgentPresetCopy::new(cx.global::<Catalog>().locale());
        // Whole-second running clock: one latched task per running stretch,
        // so ticks never announce themselves or multiply across renders.
        if session_running && !self.running_clock_active.get() {
            self.running_clock_active.set(true);
            let runtime = self.runtime.clone();
            cx.spawn(async move |this, cx| {
                loop {
                    gpui::Timer::after(Duration::from_millis(LIVE_RUN_CLOCK_INTERVAL_MS)).await;
                    let still_running = runtime
                        .update(cx, |runtime, _| {
                            runtime
                                .session
                                .as_ref()
                                .map(|session| session.snapshot().running)
                                .unwrap_or(false)
                        })
                        .unwrap_or(false);
                    if !still_running {
                        break;
                    }
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
                let _ = this.update(cx, |this, _| {
                    this.running_clock_active.set(false);
                });
            })
            .detach();
        }
        let chat_locale = cx
            .try_global::<Catalog>()
            .map_or(Locale::En, |catalog| catalog.locale());
        let chat_language = chat_locale.code();
        let clearance = if self.sidebar_open {
            0.0
        } else {
            leading_chrome_clearance(platform, window.is_fullscreen())
        };
        // Oracle `displayTitleOf`: durable title projection, then project
        // directory basename, then raw id; never transcript content chrome.
        let title: SharedString = {
            let runtime_state = self.runtime.read(cx);
            runtime_state
                .active_session_id
                .as_ref()
                .map(|id| {
                    let summary = runtime_state
                        .sessions
                        .as_ref()
                        .and_then(|sessions| sessions.list_snapshot().by_id.get(id).cloned());
                    let hint_path = runtime_state
                        .active_workspace_hint
                        .as_ref()
                        .filter(|hint| hint.session_id == *id)
                        .map(|hint| hint.path.as_str());
                    SharedString::from(oracle_session_display_title(
                        summary
                            .as_ref()
                            .and_then(|summary| summary.title.as_deref()),
                        summary.as_ref().and_then(|summary| summary.cwd.as_deref()),
                        hint_path,
                        &id.to_string(),
                    ))
                })
                .unwrap_or_else(|| cx.t(ns::SIDEBAR, "session.new.label"))
        };
        let session_key = compaction_session
            .as_ref()
            .map(|session| session.as_str().to_owned())
            .unwrap_or_else(|| "offline".to_owned());
        if session_present {
            self.session_panel_state
                .attach_probe(&session_key, "conversation-frame");
            self.session_panel_state
                .set_probe_width("conversation-frame", 0.0);
        }
        let panel_copy = session_panel_copy(chat_locale);
        let panel_visibility = self.session_panel_state.visibility();
        let panel_visibility_snapshot = panel_visibility.get_snapshot();
        let panel_presentation =
            session_panel_presentation_of(false, &panel_visibility_snapshot, &session_key);
        let panel_open = panel_presentation
            != dsh_client_ui_session_panel::units::u126b::SessionPanelPresentation::Hidden;
        let panel_toggle = {
            let entity = cx.weak_entity();
            let toggle_session_key = session_key.clone();
            let toggle: Rc<dyn Fn(&str, &mut Window, &mut App)> =
                Rc::new(move |_session, _, cx| {
                    let session_key = toggle_session_key.clone();
                    let _ = entity.update(cx, |this, cx| {
                        this.session_panel_state.toggle(&session_key);
                        cx.notify();
                    });
                });
            let toggle_available = session_present && self.session_view == NativeSessionView::Chat;
            session_panel_toggle(
                &session_key,
                toggle_available,
                panel_open,
                panel_copy.panel_name,
                if panel_open {
                    panel_copy.toggle_hide.to_owned()
                } else if toggle_available {
                    panel_copy.toggle_show.to_owned()
                } else {
                    panel_copy.toggle_unavailable.to_owned()
                },
                None,
                toggle,
                cx,
            )
        };
        let title_row = if blank {
            div().flex().flex_1().min_h(px(conv::TITLE_ROW_MIN_HEIGHT))
        } else {
            let mut row = div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .min_h(px(conv::TITLE_ROW_MIN_HEIGHT))
                .child(
                    truncated(title)
                        .max_w(px(220.0))
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary),
                );
            if let Some(label) = agent_preset_header_label(
                agent_preset_session
                    .as_ref()
                    .and_then(|session| session.agent_preset.as_deref()),
                &agent_preset_roster,
                column,
                &agent_preset_copy,
                cx,
            ) {
                row = row.child(label);
            }
            row
        };
        let actions_menu_button = icon_button("session-actions-menu", "ellipsis-outline", 16.0, cx)
            .on_click(cx.listener(|this, _, _, cx| {
                this.header_menu = if this.header_menu == Some(NativeHeaderMenu::Actions) {
                    None
                } else {
                    Some(NativeHeaderMenu::Actions)
                };
                cx.notify();
            }));
        let views_menu_button = div()
            .id("conversation-views-menu")
            .flex()
            .items_center()
            .justify_center()
            .size(px(22.0))
            .mt(px(-3.0))
            .rounded(px(radius::SM))
            .cursor_pointer()
            .text_color(p.alias_label_secondary)
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(|this, _, _, cx| {
                this.header_menu = if this.header_menu == Some(NativeHeaderMenu::Views) {
                    None
                } else {
                    Some(NativeHeaderMenu::Views)
                };
                cx.notify();
            }))
            .child(icon("ellipsis-outline").size(14.0));
        let make_tab = |id: &'static str,
                        label: &'static str,
                        active: bool,
                        view: NativeSessionView,
                        cx: &mut Context<Self>| {
            div()
                .id(id)
                .relative()
                .flex()
                .items_center()
                .min_h(px(35.0))
                .px(px(10.0))
                .mt(px(-10.0))
                .pt(px(10.0))
                .pb(px(9.0))
                .cursor_pointer()
                .text_size(px(13.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active {
                    p.alias_state_business_primary
                } else {
                    p.alias_label_tertiary
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.session_view = view;
                    cx.notify();
                }))
                .child(label)
                .when(active, |tab| {
                    tab.child(
                        div()
                            .absolute()
                            .left(px(10.0))
                            .right(px(10.0))
                            .bottom(px(0.0))
                            .h(px(2.0))
                            .rounded(px(radius::PILL))
                            .bg(p.alias_state_business_primary),
                    )
                })
        };
        let tabs = (!blank).then(|| {
            div()
                .flex()
                .items_start()
                .w_full()
                .mt(px(10.0))
                .pl(px(8.0))
                .gap(px(20.0))
                .child(
                    div()
                        .flex()
                        .gap(px(32.0))
                        .min_h(px(25.0))
                        .child(make_tab(
                            "conversation-view-chat",
                            "Chat",
                            self.session_view == NativeSessionView::Chat,
                            NativeSessionView::Chat,
                            cx,
                        ))
                        .child(make_tab(
                            "conversation-view-trajectory",
                            "Trajectory",
                            self.session_view == NativeSessionView::Trajectory,
                            NativeSessionView::Trajectory,
                            cx,
                        )),
                )
                .child(views_menu_button)
        });

        let header = div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .min_h(px(if blank { 40.0 } else { conv::HEADER_MIN_HEIGHT }))
            .pt(px(conv::HEADER_PADDING_TOP))
            .pl(px(conv::HEADER_PADDING_LEFT + clearance))
            .pr(px(conv::HEADER_PADDING_RIGHT))
            .border_b(px(0.5))
            .border_color(p.alias_border_l3)
            .window_drag_region()
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_h(px(conv::TITLE_ROW_MIN_HEIGHT))
                    .child(title_row)
                    .when(!blank && session_present, |h| {
                        h.child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(px(8.0))
                                .ml(px(20.0))
                                .child(self.session_open_target.clone())
                                .child(panel_toggle)
                                .child(actions_menu_button),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .ml(px(8.0))
                            .when(
                                session_present && !self.terminal_sidebar.is_expanded(),
                                |h| {
                                    h.child(
                                        icon_button(
                                            "expand-right-sidebar",
                                            "panel-left-outline",
                                            16.0,
                                            cx,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.toggle_terminal(&ToggleTerminal, window, cx)
                                            }),
                                        ),
                                    )
                                },
                            )
                            .when(platform.has_custom_titlebar(), |h| {
                                h.child(windows_caption_controls(cx))
                            }),
                    ),
            )
            .when_some(tabs, |h, tabs| h.child(tabs));
        let (workspace_choices, selected_workspace_id) = self.workspace_choice_projection(cx);
        let workspace_chip_label = selected_workspace_id.as_deref().and_then(|selected| {
            workspace_choices
                .iter()
                .find(|choice| choice.id == selected)
                .map(|choice| choice.title.clone())
        });
        let workspace_chip = render_workspace_chip(
            workspace_chip_label.as_deref(),
            self.workspace_picker_open,
            chat_language,
            &self.hero_dispatch,
            cx,
        );
        let body = if blank {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(8.0))
                        .pb(px(32.0))
                        .w_full()
                        .max_w(px(cm::card_max_width(column) + 2.0 * cm::SIDE_CLEARANCE))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .justify_center()
                                .gap(px(conv::HERO_HEADLINE_GAP))
                                .text_size(px(conv::HERO_HEADLINE_SIZE))
                                .line_height(px(conv::HERO_HEADLINE_LINE_HEIGHT))
                                .font_weight(FontWeight(conv::HERO_HEADLINE_WEIGHT))
                                .text_color(p.alias_label_primary)
                                .child(FishLogo::new(34.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(conv::HERO_TITLE_GAP))
                                        .child(cx.t(ns::CONVERSATION, "hero.headline"))
                                        .child(
                                            div()
                                                .mt(px(2.0))
                                                .pt(px(1.0))
                                                .px(px(7.0))
                                                .border(px(0.5))
                                                .border_color(p.alias_interactive_bg_hover)
                                                .rounded(px(radius::PILL))
                                                .bg(p.alias_state_business_tertiary)
                                                .text_color(p.alias_label_primary_bluish)
                                                .font_family(typography.code_family.clone())
                                                .text_size(px(12.0))
                                                .line_height(px(18.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .whitespace_nowrap()
                                                .child(cx.t(ns::CONVERSATION, "hero.preview")),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .relative()
                                .flex()
                                .items_center()
                                .gap(px(2.0))
                                .w_full()
                                .mt(px(4.0))
                                .pl(px(20.0))
                                .pr(px(16.0))
                                .child(workspace_chip)
                                .when_some(self.workspace_picker.clone(), |row, picker| {
                                    row.child(
                                        div().absolute().top(px(30.0)).left(px(20.0)).child(picker),
                                    )
                                }),
                        )
                        .child(self.agent_preset_seat.clone())
                        .child({
                            let shell = cx.weak_entity();
                            div()
                                .size_full()
                                .drag_over::<gpui::ExternalPaths>(|style, _, _, _| {
                                    style.bg(gpui::blue().opacity(0.08))
                                })
                                .on_drop::<gpui::ExternalPaths>(move |paths, _, cx| {
                                    let paths = paths.paths().to_vec();
                                    let _ = shell.update(cx, |this, cx| {
                                        this.intake_composer_paths(&paths, cx);
                                    });
                                })
                                .child(self.composer(true, column, &snapshot, window, cx))
                        }),
                )
                .into_any_element()
        } else if self.session_view == NativeSessionView::Trajectory {
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(self.trajectory_table.clone())
                .into_any_element()
        } else {
            let width = conv::chat_content_width(column);
            let mut terminal_rows =
                completed_turn_rows(&turn_statuses, &snapshot.turn_facts, chat_locale);
            let mut turn_ranges = Vec::new();
            for row in &mut terminal_rows {
                if let Row::TurnStatus { seq, .. } = row {
                    *seq = seq.saturating_mul(1024).saturating_sub(1);
                }
            }
            let latest_completed_turn_start = turn_statuses
                .iter()
                .filter_map(|turn| turn.process_seq.or(turn.start_seq))
                .max()
                .map(|start| start.saturating_mul(1024).saturating_sub(1));
            for turn in &turn_statuses {
                if let Some(start) = turn.start_seq {
                    let control = turn.process_seq.unwrap_or(start);
                    turn_ranges.push((
                        start.saturating_mul(1024),
                        turn.seq.saturating_mul(1024),
                        control.saturating_mul(1024).saturating_sub(1),
                    ));
                }
            }
            let browser_rows = browser_rows_tail_within(
                &snapshot,
                chat_language,
                self.transcript_limits.max_item_bytes,
                self.transcript_limits.max_items,
                self.transcript_limits.max_bytes,
            );
            let mut base_rows = browser_rows;
            base_rows.extend(terminal_rows);
            base_rows.sort_by_key(Row::seq);
            if !turn_ranges.is_empty() {
                let session_prefix = compaction_session
                    .as_ref()
                    .map(|session| session.as_str().to_owned())
                    .unwrap_or_else(|| "offline".to_owned());
                let open_rows = self.process_open_rows.borrow();
                base_rows.retain(|row| {
                    let process = matches!(
                        row,
                        Row::Reasoning { .. } | Row::Tool { .. } | Row::Process { .. }
                    );
                    if !process {
                        return true;
                    }
                    let seq = row.seq();
                    turn_ranges.iter().all(|(start, end, control)| {
                        if seq < *start || seq >= *end {
                            return true;
                        }
                        {
                            let key = format!("{session_prefix}:turn:{control}");
                            let manually_toggled = open_rows.contains(&key);
                            let default_open = latest_completed_turn_start == Some(*control);
                            if manually_toggled {
                                !default_open
                            } else {
                                default_open
                            }
                        }
                    })
                });
            }
            let mut transcript_rows = merge_turn_tail_rows(base_rows, turn_tail_rows);
            if live_open_state == Some(api::OpenState::Loading)
                || (shell_phase == ConversationShellPhase::Settling && live_open_state.is_none())
            {
                transcript_rows.insert(
                    0,
                    Row::Notice {
                        seq: 0,
                        text: chat_t(chat_locale, "chat.loadingHistory"),
                    },
                );
            }
            if session_running || running_turn_start_ms.is_some() {
                transcript_rows.push(Row::RunningStatus {
                    start_time_ms: running_turn_start_ms,
                    now_ms: chrono::Utc::now().timestamp_millis(),
                    holding: !session_running && running_turn_start_ms.is_some(),
                });
            }
            retain_rows_tail_within(
                &mut transcript_rows,
                self.transcript_limits.max_items,
                self.transcript_limits.max_bytes,
            );
            let transcript_session_key_for_skills = compaction_session
                .as_ref()
                .map(|session| session.as_str().to_owned())
                .unwrap_or_else(|| "offline".to_owned());
            let mut active_skill_keys = BTreeSet::new();
            let mut skill_row_entities = Vec::with_capacity(transcript_rows.len());
            for row in &transcript_rows {
                let mut item = None;
                if let Row::Tool {
                    call_id,
                    name,
                    depth,
                    ..
                } = row
                {
                    if name == "skill" {
                        if let Some(call) = skill_call_from_tool_row(row) {
                            let key = format!("{transcript_session_key_for_skills}:{call_id}");
                            active_skill_keys.insert(key.clone());
                            let entity = if let Some(existing) = self.skill_rows.get(&key).cloned()
                            {
                                let _ = existing.update(cx, |skill_row, cx| {
                                    skill_row.update(&call, None, cx);
                                });
                                existing
                            } else {
                                let entity = cx.new(|cx| SkillRow::new(&call, None, cx));
                                self.skill_rows.insert(key, entity.clone());
                                entity
                            };
                            item = Some((entity, *depth));
                        }
                    }
                }
                skill_row_entities.push(item);
            }
            self.skill_rows
                .retain(|key, _| active_skill_keys.contains(key));
            let compaction_available = session_connected && compaction_session.is_some();
            if let Some(session) = compaction_session.as_ref() {
                let prefix = format!("{}:", session.as_str());
                let mut retired = Vec::new();
                {
                    let mut states = self.compaction_interactions.borrow_mut();
                    for (row_seq, state) in states.iter_mut() {
                        if !state.identity.starts_with(&prefix)
                            && let Some(epoch) = state.cancel()
                        {
                            retired.push((*row_seq, epoch));
                        }
                    }
                    states.retain(|_, state| state.identity.starts_with(&prefix));
                }
                if !retired.is_empty() {
                    let mut cancellations = self.compaction_cancellations.borrow_mut();
                    for key in retired {
                        if let Some(cancellation) = cancellations.remove(&key) {
                            cancellation.cancel();
                        }
                    }
                }
            }
            let shell_weak = cx.weak_entity();
            let mut compaction_bindings: Vec<Option<CompactionRowBinding>> = Vec::new();
            for row in &transcript_rows {
                let Row::Compaction {
                    seq,
                    summary_event_seq,
                    ..
                } = row
                else {
                    compaction_bindings.push(None);
                    continue;
                };
                let available = compaction_available && summary_event_seq.is_some();
                let identity = format!(
                    "{}:{seq}:{}",
                    compaction_session
                        .as_ref()
                        .map(|session| session.as_str())
                        .unwrap_or("offline"),
                    summary_event_seq
                        .map(|summary_seq| summary_seq.to_string())
                        .unwrap_or_else(|| "none".into())
                );
                let interaction = {
                    let mut states = self.compaction_interactions.borrow_mut();
                    while states.len() >= 128 && !states.contains_key(seq) {
                        let Some(oldest) = states.keys().next().copied() else {
                            break;
                        };
                        states.remove(&oldest);
                    }
                    let state = states
                        .entry(*seq)
                        .or_insert_with(|| CompactionInteractionState::new(identity.clone()));
                    if let Some(retired) = state.reset_identity(identity) {
                        if let Some(cancellation) = self
                            .compaction_cancellations
                            .borrow_mut()
                            .remove(&(*seq, retired))
                        {
                            cancellation.cancel();
                        }
                    }
                    state.clone()
                };
                let open = if let (true, Some(summary_seq)) = (available, *summary_event_seq) {
                    let weak = shell_weak.clone();
                    let row_seq = *seq;
                    std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                        let _ = weak.update(cx, |this, cx| {
                            this.open_compaction(row_seq, summary_seq, cx);
                        });
                    })
                        as dsh_client_ui_chat::units::u116b::controls::RowCallback
                } else {
                    std::rc::Rc::new(|_: &mut Window, _: &mut App| {})
                        as dsh_client_ui_chat::units::u116b::controls::RowCallback
                };
                compaction_bindings.push(Some(CompactionRowBinding {
                    available,
                    interaction,
                    open,
                }));
            }
            if let Some(error) = runtime_error {
                transcript_rows.push(Row::Error {
                    seq: 0,
                    text: error,
                });
                compaction_bindings.push(None);
            }
            let workflow_rows: Vec<_> = workflow_nodes
                .iter()
                .filter_map(|node| self.workflow_panels.get(&node.key).cloned())
                .collect();
            let chat_row_count = transcript_rows.len();
            let workflow_row_count = workflow_rows.len();
            // The session-level running indicator is already the final
            // transcript row above, so it participates in tail retention and
            // memory budgeting. Do not add a second copy outside that window.
            let row_count = chat_row_count + workflow_row_count;
            if self.transcript_list.item_count() != row_count {
                self.transcript_list.reset(row_count);
            }
            let detailed_usage = self
                .setting("ui-chat", "performanceUsage")
                .and_then(Value::as_str)
                .and_then(PerformanceUsageMode::parse)
                .unwrap_or_default()
                == PerformanceUsageMode::Detailed;
            let usage_open_turns = self.usage_open_turns.clone();
            let copied_turn = self.copied_turn.map(|(turn, _)| turn);
            let shell_entity = cx.entity();
            let transcript_session_key = compaction_session
                .as_ref()
                .map(|session| session.as_str().to_owned())
                .unwrap_or_else(|| "offline".to_owned());
            let now_ms = chrono::Utc::now().timestamp_millis();
            let latest_tail_turn = transcript_rows
                .iter()
                .filter_map(|row| match row {
                    Row::TurnTail { data, .. } => Some(data.turn),
                    _ => None,
                })
                .max();
            let transcript_scroll_entity = cx.entity();
            self.transcript_list
                .set_scroll_handler(move |event, _, cx| {
                    let scrolled_up = event.is_scrolled && event.visible_range.end < event.count;
                    let _ = transcript_scroll_entity.update(cx, |this, cx| {
                        if this.transcript_scrolled_up != scrolled_up {
                            this.transcript_scrolled_up = scrolled_up;
                            cx.notify();
                        }
                    });
                });
            let transcript_list = gpui::list(self.transcript_list.clone(), move |index, _, cx| {
                let turn_tail_interaction;
                let system_prompt_interaction;
                let process_interaction;
                let row = if index < chat_row_count {
                    if let Row::SystemPrompt { seq, .. } = &transcript_rows[index] {
                        let key = format!("{transcript_session_key}:{seq}");
                        let open = shell_entity
                            .read(cx)
                            .system_prompt_open_rows
                            .borrow()
                            .contains(&key);
                        let entity = shell_entity.clone();
                        let toggle = Rc::new(move |_: &mut Window, cx: &mut App| {
                            let _ = entity.update(cx, |this, cx| {
                                let mut rows = this.system_prompt_open_rows.borrow_mut();
                                if !rows.insert(key.clone()) {
                                    rows.remove(&key);
                                }
                                while rows.len() > 128 {
                                    let Some(oldest) = rows.iter().next().cloned() else {
                                        break;
                                    };
                                    rows.remove(&oldest);
                                }
                                drop(rows);
                                cx.notify();
                            });
                        })
                            as dsh_client_ui_chat::units::u116b::controls::RowCallback;
                        system_prompt_interaction = Some(SystemPromptInteraction { open, toggle });
                    } else {
                        system_prompt_interaction = None;
                    }
                    let process_key = match &transcript_rows[index] {
                        Row::Reasoning { seq, .. } => Some(format!("reasoning:{seq}")),
                        Row::Tool { seq, call_id, .. } => Some(format!("tool:{seq}:{call_id}")),
                        Row::TurnStatus { seq, .. } => Some(format!("turn:{seq}")),
                        _ => None,
                    };
                    if let Some(identity) = process_key {
                        let key = format!("{transcript_session_key}:{identity}");
                        let manually_toggled = shell_entity
                            .read(cx)
                            .process_open_rows
                            .borrow()
                            .contains(&key);
                        let default_open = matches!(&transcript_rows[index], Row::TurnStatus { seq, .. } if latest_completed_turn_start == Some(*seq));
                        let open = if matches!(&transcript_rows[index], Row::TurnStatus { .. }) {
                            if manually_toggled {
                                !default_open
                            } else {
                                default_open
                            }
                        } else {
                            manually_toggled
                        };
                        let entity = shell_entity.clone();
                        let toggle = Rc::new(move |_: &mut Window, cx: &mut App| {
                            let _ = entity.update(cx, |this, cx| {
                                let mut rows = this.process_open_rows.borrow_mut();
                                if let Some(index) = rows.iter().position(|row| row == &key) {
                                    rows.remove(index);
                                } else {
                                    rows.push_back(key.clone());
                                }
                                while rows.len() > 128 {
                                    rows.pop_front();
                                }
                                drop(rows);
                                cx.notify();
                            });
                        })
                            as dsh_client_ui_chat::units::u116b::controls::RowCallback;
                        process_interaction = Some(ProcessRowInteraction { open, toggle });
                    } else {
                        process_interaction = None;
                    }
                    if let Row::TurnTail {
                        data,
                        has_later_chat_node,
                        ..
                    } = &transcript_rows[index]
                    {
                        let turn = data.turn;
                        let at_seq = data.seq;
                        let parent_message_id = data
                            .closing
                            .as_ref()
                            .and_then(|closing| closing.final_node.as_ref())
                            .and_then(|final_node| final_node.message_id.clone());
                        let copy_text = data
                            .closing
                            .as_ref()
                            .map(|closing| {
                                dsh_client_ui_chat::units::u116b::turn_tail::assistant_text(
                                    &closing.blocks,
                                )
                            })
                            .unwrap_or_default();
                        let copy_action = {
                            let entity = shell_entity.clone();
                            Rc::new(move |_window: &mut Window, cx: &mut App| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                                let mut epoch = 0_u64;
                                let _ = entity.update(cx, |this, cx| {
                                    epoch = this
                                        .copied_turn
                                        .map(|(_, epoch)| epoch.wrapping_add(1))
                                        .unwrap_or(0);
                                    this.copied_turn = Some((turn, epoch));
                                    cx.notify();
                                });
                                let entity = entity.clone();
                                cx.spawn(async move |cx| {
                                    Timer::after(Duration::from_secs(1)).await;
                                    let _ = entity.update(cx, |this, cx| {
                                        if this.copied_turn == Some((turn, epoch)) {
                                            this.copied_turn = None;
                                            cx.notify();
                                        }
                                    });
                                })
                                .detach();
                            })
                                as dsh_client_ui_chat::units::u116b::controls::RowCallback
                        };
                        let usage_dispatch = {
                            let entity = shell_entity.clone();
                            Rc::new(
                                move |gesture: TurnUsageGesture,
                                      _window: &mut Window,
                                      cx: &mut App| {
                                    let _ = entity.update(cx, |this, cx| {
                                        apply_turn_usage_gesture(
                                            &mut this.usage_open_turns,
                                            &mut this.usage_toggle_suppressions,
                                            turn,
                                            gesture,
                                        );
                                        if this.usage_open_turns.len() > MAX_RESIDENT_TURN_TAILS
                                            && let Some(oldest) =
                                                this.usage_open_turns.iter().next().copied()
                                        {
                                            this.usage_open_turns.remove(&oldest);
                                            this.usage_toggle_suppressions.remove(&oldest);
                                        }
                                        cx.notify();
                                    });
                                },
                            ) as TurnUsageDispatch
                        };
                        let branch_action = {
                            let entity = shell_entity.clone();
                            Rc::new(move |_window: &mut Window, cx: &mut App| {
                                let _ = entity.update(cx, |this, cx| {
                                    this.branch_turn_at(at_seq, parent_message_id.clone(), cx);
                                });
                            })
                                as dsh_client_ui_chat::units::u116b::controls::RowCallback
                        };
                        turn_tail_interaction = Some(TurnTailInteraction {
                            view: dsh_client_ui_chat::units::u116b::turn_tail::TurnTailViewModel {
                                detailed_usage,
                                fork_allowed: session_connected,
                                has_later_chat_node: *has_later_chat_node,
                                ends_with_response: latest_tail_turn == Some(turn)
                                    && data.closing.is_some(),
                                usage_open: usage_open_turns.contains(&turn),
                                copied: copied_turn == Some(turn),
                                now_ms,
                            },
                            copy_action,
                            branch_action,
                            usage_dispatch,
                            locale: chat_locale,
                        });
                    } else {
                        turn_tail_interaction = None;
                    }
                    if let Some((skill_entity, depth)) =
                        skill_row_entities.get(index).cloned().flatten()
                    {
                        div()
                            .pl(px((depth as f32) * 16.0))
                            .child(skill_entity)
                            .into_any_element()
                    } else {
                        render_row_with_interactions(
                            &transcript_rows[index],
                            compaction_bindings[index].as_ref(),
                            turn_tail_interaction.as_ref(),
                            system_prompt_interaction.as_ref(),
                            process_interaction.as_ref(),
                            cx,
                        )
                    }
                } else if index - chat_row_count < workflow_row_count {
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .child(workflow_rows[index - chat_row_count].clone())
                        .into_any_element()
                } else {
                    div().into_any_element()
                };
                div()
                    .flex()
                    .justify_center()
                    .w_full()
                    .pt(px(if index == 0 { 16.0 } else { 8.0 }))
                    .pb(px(if index + 1 == row_count { 16.0 } else { 8.0 }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(width))
                            .max_w(relative(1.0))
                            .child(row),
                    )
                    .into_any_element()
            })
            .w_full()
            .h_full();
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(list_scroll_area(
                            &self.transcript_list,
                            Elevation::L1,
                            transcript_list,
                            cx,
                        ))
                        .when(self.transcript_scrolled_up, |container| {
                            container.child(
                                div()
                                    .id("conversation-scroll-to-bottom")
                                    .absolute()
                                    .right(px(24.0))
                                    .bottom(px(16.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(34.0))
                                    .rounded(px(17.0))
                                    .bg(p.alias_button_floating_fill)
                                    .shadow_lg()
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(p.alias_button_floating_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if row_count > 0 {
                                            this.transcript_list
                                                .scroll_to_reveal_item(row_count - 1);
                                        }
                                        this.transcript_scrolled_up = false;
                                        cx.stop_propagation();
                                        cx.notify();
                                    }))
                                    .child(
                                        icon("chevron-down-outline")
                                            .size(16.0)
                                            .color(p.alias_label_primary),
                                    ),
                            )
                        }),
                )
                .child(
                    div()
                        .when(shell_phase == ConversationShellPhase::Settling, |seat| {
                            // Keep the composer in the normal paint path while
                            // settling. GPUI visibility shortcuts child paint
                            // after prepaint; opacity preserves the same visual
                            // state without breaking nested input/deferred
                            // element lifecycles.
                            seat.opacity(0.0)
                        })
                        .child({
                            let shell = cx.weak_entity();
                            div()
                                .size_full()
                                .drag_over::<gpui::ExternalPaths>(|style, _, _, _| {
                                    style.bg(gpui::blue().opacity(0.08))
                                })
                                .on_drop::<gpui::ExternalPaths>(move |paths, _, cx| {
                                    let paths = paths.paths().to_vec();
                                    let _ = shell.update(cx, |this, cx| {
                                        this.intake_composer_paths(&paths, cx);
                                    });
                                })
                                .child(self.composer(false, column, &snapshot, window, cx))
                        }),
                )
                .into_any_element()
        };
        let menu_overlay = self.header_menu.and_then(|menu| {
            if blank || !session_present {
                return None;
            }
            let entity = cx.weak_entity();
            let close = move |cx: &mut App| {
                let _ = entity.update(cx, |this, cx| {
                    this.header_menu = None;
                    cx.notify();
                });
            };
            let close = Rc::new(close);
            let mut rows = div().flex().flex_col().p(px(4.0));
            if menu == NativeHeaderMenu::Views {
                for (index, label) in ["Browse other plugins", "Create your plugin"]
                    .iter()
                    .enumerate()
                {
                    let close = close.clone();
                    rows = rows.child(native_header_menu_row(
                        if index == 0 {
                            "conversation-view-menu-browse"
                        } else {
                            "conversation-view-menu-create"
                        },
                        if index == 0 {
                            "browse-outline"
                        } else {
                            "plus-outline"
                        },
                        *label,
                        move |_, _, cx| {
                            close(cx);
                        },
                        cx,
                    ));
                }
            } else {
                let markdown = native_session_markdown(&snapshot);
                let copy_close = close.clone();
                rows = rows.child(native_header_menu_row(
                    "session-copy-markdown",
                    "copy-outline",
                    "Copy Session as Markdown",
                    move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(markdown.clone()));
                        copy_close(cx);
                    },
                    cx,
                ));
                let log = serde_json::to_string_pretty(&snapshot).unwrap_or_default();
                let download_close = close.clone();
                rows = rows.child(native_header_menu_row(
                    "session-download-log",
                    "download-outline",
                    "Download session log",
                    move |_, _, cx| {
                        let path = std::env::var("HOME")
                            .map(|home| format!("{home}/Downloads/dsh-session-log.json"))
                            .unwrap_or_else(|_| "dsh-session-log.json".to_owned());
                        let _ = std::fs::write(path, log.clone());
                        download_close(cx);
                    },
                    cx,
                ));
                rows = rows.child(div().h(px(1.0)).my(px(4.0)).bg(p.alias_border_l3));
                let open_path = self.session_open_path_cell.borrow().clone();
                let open_close = close.clone();
                rows = rows.child(native_header_menu_row(
                    "session-open-in",
                    "folder-open-outline",
                    "Open in",
                    move |_, _, cx| {
                        if let Some(path) = &open_path {
                            let _ = std::process::Command::new("open").arg(path).spawn();
                        }
                        open_close(cx);
                    },
                    cx,
                ));
                rows = rows.child(div().h(px(1.0)).my(px(4.0)).bg(p.alias_border_l3));
                let feedback_close = close.clone();
                rows = rows.child(native_header_menu_row(
                    "session-feedback",
                    "share-outline",
                    "Feedback",
                    move |_, _, cx| {
                        let _ = std::process::Command::new("open")
                            .arg("https://github.com/deepseek-ai/deepseek-harness/issues")
                            .spawn();
                        feedback_close(cx);
                    },
                    cx,
                ));
            }
            let (top, right) = if menu == NativeHeaderMenu::Views {
                (72.0, column - 96.0)
            } else {
                (38.0, 44.0)
            };
            Some(
                div()
                    .absolute()
                    .top(px(top))
                    .right(px(right))
                    .child(
                        rows.w(px(240.0))
                            .rounded(px(radius::MD))
                            .border(px(1.0))
                            .border_color(p.alias_border_l2)
                            .bg(p.alias_bg_layer_2)
                            .shadow(cx.theme().elevation_prominent(p.alias_border_l1)),
                    )
                    .into_any_element(),
            )
        });
        let session_panel_overlay = (panel_open && session_present).then(|| {
            let path = self
                .session_open_path_cell
                .borrow()
                .clone()
                .unwrap_or_else(|| session_key.clone());
            let entry = SessionPanelSectionEntry {
                id: ENVIRONMENT_SECTION_ID.to_owned(),
                label: panel_copy.section_environment.to_owned(),
                order: 0,
            };
            let row = native_session_project_row(&path, cx);
            let mut sections = vec![
                dsh_client_ui_session_panel::units::u126b::SessionPanelSectionView {
                    entry,
                    actions: None,
                    body: Some(row),
                },
            ];
            if let Some(list) = self
                .runtime
                .read(cx)
                .sessions
                .as_ref()
                .map(|sessions| sessions.list_snapshot())
            {
                let (catalogs, summaries) = native_subagent_catalogs_and_summaries(&list);
                let shell = cx.entity().downgrade();
                let open_child: dsh_client_ui_subagent::units::u156a::AddressAction =
                    Rc::new(move |address, _, app| {
                        let child = api::SessionId::from(address.child_session_id.clone());
                        if let Some(entity) = shell.upgrade() {
                            let _ = entity.update(app, |this, cx| {
                                this.open_session_or_archived_notice(child.as_str(), cx);
                            });
                        }
                    });
                let actions = CatalogActions {
                    open_child: open_child.clone(),
                    open_child_aside: open_child,
                    prepare_level: Rc::new(|_, _, _| {}),
                    on_opened: Rc::new(|_, _| {}),
                };
                let section = match self.session_panel_subagents.as_ref() {
                    Some((mounted_session, section)) if *mounted_session == session_key => {
                        section.clone()
                    }
                    _ => {
                        let section = cx.new(|cx| {
                            SubagentsSectionView::new(
                                session_key.clone(),
                                SubagentCopy::new(cx.global::<Catalog>().locale()),
                                actions,
                                None,
                                cx,
                            )
                        });
                        self.session_panel_subagents = Some((session_key.clone(), section.clone()));
                        section
                    }
                };
                section.update(cx, |section, cx| {
                    section.set_data(catalogs, summaries, cx);
                    section.set_reduced_motion(false, cx);
                });
                sections.push(
                    dsh_client_ui_session_panel::units::u126b::SessionPanelSectionView {
                        entry: SessionPanelSectionEntry {
                            id: "subagents".to_owned(),
                            label: SubagentCopy::new(cx.global::<Catalog>().locale())
                                .t("section.title")
                                .to_string(),
                            order: 10,
                        },
                        actions: None,
                        body: Some(section.into_any_element()),
                    },
                );
            }
            session_panel(
                dsh_client_ui_session_panel::units::u126b::SessionPanelRenderInput {
                    presentation: panel_presentation,
                    sections,
                    aside_gutter: 360.0,
                    aside_width: 360.0,
                    end_reserve_max: 348.0,
                    viewport_height: 800.0,
                    composer_height: 120.0,
                    reserve_requested: false,
                    motion_phase: None,
                    dragged_section: None,
                    drop_target: None,
                    hovered_head: None,
                    movable_shown_sections: 0,
                    reduced_motion: false,
                },
                cx,
            )
        });
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(column))
            .min_w_0()
            .h_full()
            .bg(p.alias_bg_base)
            .font_family(typography.text_family.clone())
            .debug_selector(|| "conversation-column".into())
            .child(header)
            .child(body)
            .when_some(menu_overlay, |root, overlay| root.child(overlay))
            .when_some(session_panel_overlay, |root, panel| {
                root.child(div().absolute().top(px(76.0)).right(px(12.0)).child(panel))
            })
    }
}

impl Render for HarnessShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_shortcut_catalog_locale(cx);
        self.sync_shortcut_reference(window, cx);
        if self.workspace_dirty {
            self.workspace_dirty = false;
            let snapshot = self.workspace_snapshot.clone();
            self.workspace_browser.update(cx, |browser, cx| {
                browser.replace_snapshot(snapshot, cx);
            });
        }
        let remote_session_id = {
            let runtime = self.runtime.read(cx);
            runtime
                .session_runtime
                .as_ref()
                .map(|owner| owner.reference.session_id().clone())
        };
        if let Some(session_id) = remote_session_id {
            if self.session_id.0 != session_id.as_str() {
                self.session_id = SessionId(session_id.as_str().to_owned());
                self.workflow_panels.clear();
                // The oracle remounts dock pills per session, so an open
                // statistics dialog never survives a session switch.
                self.composer_stats_open = ComposerStatsOpen::default();
                self.usage_open_turns.clear();
                self.usage_toggle_suppressions.clear();
                self.copied_turn = None;
            }
            if self.right_sidebar.read(cx).controller.session_id != session_id.as_str() {
                self.right_sidebar.update(cx, |view, cx| {
                    view.controller.session_id = session_id.as_str().to_owned();
                    cx.notify();
                });
            }
        }
        self.sync_terminal_session();
        let _ = self.ensure_terminal_service(cx);
        self.ensure_terminal_watch();
        self.sync_workspace_sessions(cx);
        self.sync_workflow_panels(window, cx);
        self.coordinate_settings_onboarding(window, cx);
        self.start_terminal_pump(cx);
        let viewport = f32::from(window.viewport_size().width);
        if layout::should_auto_collapse(self.last_viewport, viewport) {
            self.sidebar_open = false;
        }
        self.last_viewport = viewport;
        let presentation = SidebarPresentation::for_viewport(viewport);
        let drawer = presentation == SidebarPresentation::Drawer;
        let requested = if self.sidebar_open && !drawer {
            self.sidebar_width
        } else {
            0.0
        };
        let collapsed = if drawer {
            0.0
        } else {
            layout::SIDEBAR_COLLAPSED
        };
        let session_present = self.runtime.read(cx).active_session_id.is_some();
        let (right_sidebar_requested, right_fullscreen) = {
            let controller = &self.right_sidebar.read(cx).controller;
            let expanded = session_present && controller.is_expanded();
            (
                if expanded {
                    controller.layout.width
                } else {
                    0.0
                },
                expanded && (controller.layout.fullscreen || viewport < 768.0),
            )
        };
        let terminal_expanded = session_present && self.terminal_sidebar.is_expanded();
        let terminal_fullscreen =
            terminal_expanded && (self.terminal_sidebar.layout.fullscreen || viewport < 768.0);
        let terminal_requested = if terminal_expanded {
            if self.terminal_sidebar.layout.width_customized {
                self.terminal_sidebar.layout.width
            } else {
                layout::RIGHTBAR_MIN.max((viewport * layout::RIGHTBAR_DEFAULT_RATIO).round())
            }
        } else {
            0.0
        };
        // Workspace files are hosted in the unified right dock, so they do not
        // allocate a separate right-panel track here.
        let rightbar = right_sidebar_requested + terminal_requested;
        let columns = layout::compute_columns(viewport, requested, rightbar, collapsed, false);
        let [right_sidebar_width, terminal_width, _] = scaled_right_panel_widths(
            [right_sidebar_requested, terminal_requested, 0.0],
            columns.rightbar,
        );
        let terminal_draw_width = if terminal_fullscreen {
            viewport + 1.0
        } else {
            terminal_width
        };
        self.right_sidebar.update(cx, |view, _| {
            view.set_rendered_width((right_sidebar_requested > 0.0).then_some(right_sidebar_width));
        });
        let theme = cx.theme();
        let p = theme.palette;
        let background = theme.window_background();
        let mut root = div()
            .id("harness-shell")
            .relative()
            .flex()
            .size_full()
            .bg(background)
            .key_context("HarnessShell")
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::new_session))
            .on_action(cx.listener(Self::close_drawer))
            .on_action(cx.listener(Self::toggle_terminal))
            .on_action(cx.listener(Self::new_terminal))
            .on_action(cx.listener(Self::toggle_files))
            .on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(|_, _: &FocusNext, window, _| window.focus_next()))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, _| window.focus_prev()))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if InputModality::set(cx, InputModality::Keyboard) {
                    cx.notify();
                }
                if !this.settings_writable {
                    return;
                }
                let modifiers = event.keystroke.modifiers;
                if modifiers.function {
                    return;
                }
                let code = match event.keystroke.key.as_str() {
                    "=" => "Equal",
                    "-" => "Minus",
                    _ => return,
                };
                let gesture = FontSizeGesture {
                    code,
                    control: modifiers.control,
                    alt: modifiers.alt,
                    shift: modifiers.shift,
                    meta: modifiers.platform,
                    repeat: event.is_held,
                    region_terminal: this.terminal_focus.is_focused(window),
                    ..FontSizeGesture::default()
                };
                let Some(delta) = match_font_size_gesture(&gesture, cfg!(target_os = "macos"))
                else {
                    return;
                };
                this.theme_runtime.adjust_font_sizes(delta);
                this.theme_rows_changed(cx);
                cx.stop_propagation();
            }))
            .capture_key_down(cx.listener(Self::shortcut_key_down))
            .capture_key_up(cx.listener(Self::shortcut_key_up))
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                this.composer_stats_open.begin_pointer_sequence();
                this.usage_toggle_suppressions.clear();
                if InputModality::set(cx, InputModality::Pointer) {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if InputModality::set(cx, InputModality::Pointer) {
                        cx.notify();
                    }
                    if this.language_menu_open {
                        this.language_menu_open = false;
                        cx.notify();
                    }
                }),
            )
            .on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    this.sidebar_drag = None;
                    this.right_split_drag = None;
                    this.right_float_drag = None;
                    if let Some(drag) = this.right_tab_drag.take() {
                        let x = f32::from(event.position.x);
                        let y = f32::from(event.position.y);
                        let moved = (x - drag.origin_x).abs() + (y - drag.origin_y).abs();
                        if moved >= 6.0 {
                            let viewport = f32::from(window.viewport_size().width);
                            let terminal_width = if this.terminal_sidebar.layout.fullscreen {
                                viewport + 1.0
                            } else {
                                this.terminal_sidebar.layout.width
                            };
                            let start = (viewport - terminal_width).min(viewport).max(0.0);
                            let local_x = x - start;
                            let ratio = clamp_split_ratio(this.terminal_sidebar.layout.split_ratio);
                            let primary_width = if this.terminal_sidebar.layout.secondary.is_some()
                            {
                                terminal_width * ratio
                            } else {
                                terminal_width
                            };
                            let target_pane = if this.terminal_sidebar.layout.secondary.is_some()
                                && local_x >= primary_width
                            {
                                "secondary"
                            } else {
                                "primary"
                            };
                            if y <= 38.0 {
                                let target_start = if target_pane == "secondary" {
                                    primary_width
                                } else {
                                    0.0
                                };
                                let width_estimate = 90.0;
                                let index = ((local_x - target_start - 10.0) / width_estimate)
                                    .floor()
                                    .max(0.0) as usize;
                                let _ = this.terminal_sidebar.place(&drag.key, target_pane, index);
                            } else if target_pane != drag.pane_id {
                                let index = if target_pane == "secondary" {
                                    this.terminal_sidebar
                                        .layout
                                        .secondary
                                        .as_ref()
                                        .map(|pane| pane.tabs.len())
                                        .unwrap_or(0)
                                } else {
                                    this.terminal_sidebar.layout.primary.tabs.len()
                                };
                                let _ = this.terminal_sidebar.place(&drag.key, target_pane, index);
                            } else if this.terminal_sidebar.layout.secondary.is_none()
                                && local_x > terminal_width * 0.6
                            {
                                let _ = this.terminal_sidebar.split(&drag.key);
                            }
                            cx.notify();
                        }
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if !event.dragging() {
                    this.sidebar_drag = None;
                    this.right_split_drag = None;
                    this.right_float_drag = None;
                    this.right_tab_drag = None;
                    return;
                }
                let x = f32::from(event.position.x);
                let y = f32::from(event.position.y);
                if let Some(drag) = this.right_tab_drag.as_mut() {
                    drag.x = x;
                    drag.y = y;
                    cx.notify();
                }
                if let Some((origin, width)) = this.sidebar_drag {
                    this.sidebar_width = layout::clamp_width(
                        width + x - origin,
                        layout::SIDEBAR_MIN,
                        layout::SIDEBAR_MAX,
                    );
                    cx.notify();
                }
                if let Some((origin, start_ratio)) = this.right_split_drag {
                    let width = this.terminal_sidebar.layout.width.max(1.0);
                    this.terminal_sidebar
                        .resize_split(start_ratio + (x - origin) / width);
                    cx.notify();
                }
                if let Some(drag) = this.right_float_drag.clone() {
                    let viewport_width = f32::from(window.viewport_size().width);
                    let viewport_height = f32::from(window.viewport_size().height);
                    if drag.resize {
                        let width = drag.width + x - drag.origin_x;
                        let height = drag.height + y - drag.origin_y;
                        this.terminal_sidebar
                            .resize_floating(&drag.pane_id, width, height);
                    } else {
                        let width = drag.width;
                        let height = drag.height;
                        let (next_x, next_y) = clamp_floating_position(
                            drag.x + x - drag.origin_x,
                            drag.y + y - drag.origin_y,
                            width,
                            height,
                            viewport_width,
                            viewport_height,
                        );
                        this.terminal_sidebar
                            .move_floating(&drag.pane_id, next_x, next_y);
                    }
                    cx.notify();
                }
            }));
        if columns.sidebar > 0.0 {
            root = root.child(self.sidebar(columns.sidebar, false, window, cx));
        }
        if let Some(panel_id) = self.sidebar_state.active_panel_id.clone()
            && let Some(panel) = self.main_panel(&panel_id, cx)
        {
            root = root.child(panel);
        } else {
            root = root.child(self.conversation(columns.center, window, cx));
        }
        if right_sidebar_width > 0.0 && !right_fullscreen {
            root = root.child(self.right_sidebar.clone());
        }
        if terminal_draw_width > 0.0 && !terminal_fullscreen {
            let height = f32::from(window.viewport_size().height);
            root = root.child(self.terminal_sidebar(terminal_draw_width, height, window, cx));
        }
        // Workspace files render as a tab inside the unified right dock surface.
        if !drawer && self.sidebar_open {
            let width = self.sidebar_width;
            root = root.child(
                div()
                    .id("left-panel-resize")
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(columns.sidebar - 4.0))
                    .w(px(8.0))
                    .cursor(CursorStyle::ResizeLeftRight)
                    .focusable()
                    .tab_index(0)
                    .focus_ring_inset(cx)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                            this.sidebar_drag = Some((f32::from(event.position.x), width));
                            cx.stop_propagation();
                        }),
                    )
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                        let distance = match event.keystroke.key.as_str() {
                            "left" => -16.0,
                            "right" => 16.0,
                            _ => return,
                        };
                        this.sidebar_width = layout::clamp_width(
                            width + distance,
                            layout::SIDEBAR_MIN,
                            layout::SIDEBAR_MAX,
                        );
                        cx.stop_propagation();
                        cx.notify();
                    })),
            );
        }
        if right_fullscreen {
            root = root.child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(px(viewport + 1.0))
                    .child(self.right_sidebar.clone()),
            );
        }
        if terminal_fullscreen {
            let height = f32::from(window.viewport_size().height);
            root = root.child(
                div()
                    .id("right-dock-fullscreen-layer")
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(px(viewport + 1.0))
                    .child(self.terminal_sidebar(terminal_draw_width, height, window, cx)),
            );
        }
        root = root.child(self.open_toast.clone());
        root = root.child(self.workspace_toast.clone());
        root = root.child(self.session_rename_dialog.clone());
        root = root.child(self.workspace_dialogs.clone());
        root = root.child(self.archive_confirm_dialog.clone());
        if self.settings_state.open {
            let rows = self.settings_rows(cx);
            self.settings_panel_focus.sync_rows(&rows, cx);
            let active = self
                .settings_state
                .resolved_active(rows.as_slice())
                .map(str::to_owned);
            let initial_focus = self
                .settings_panel_focus
                .initial_focus(active.as_deref())
                .clone();
            let body = self.settings_section_body(active.as_deref(), window, cx);
            let settings_sections = self.settings_sections.clone();
            let focus_panel = self.settings_focus_pending;
            if focus_panel && self.settings_previous_focus.is_none() {
                self.settings_previous_focus = window.focused(cx);
            }
            self.settings_focus_pending = false;
            root = root.child(render_settings_panel(
                &self.settings_sections,
                &rows,
                active.as_deref(),
                Some(&self.settings_document),
                &self.settings_nav_scroll,
                &self.settings_options_scroll,
                body,
                f32::from(window.viewport_size().width),
                f32::from(window.viewport_size().height),
                window.is_fullscreen(),
                &self.settings_panel_focus,
                cx.global::<Catalog>().locale(),
                &self.settings_dispatch,
                cx,
            ));
            if focus_panel {
                initial_focus.focus(window);
            }
        }
        if let Some(mount) = &self.onboarding_mount {
            match mount {
                SettingsOnboardingMount::Welcome { entity, .. } => {
                    root = root.child(entity.clone());
                }
                SettingsOnboardingMount::DeepSeek { entity, .. } => {
                    root = root.child(entity.clone());
                }
            }
        }
        root = root.child(
            self.account_ui
                .update(cx, |ui, cx| ui.render_shell_overlay(window, cx)),
        );
        if drawer && self.sidebar_open {
            let width = layout::SIDEBAR_DEFAULT.min(viewport);
            root = root
                .child(
                    div()
                        .id("drawer-mask")
                        .absolute()
                        .inset_0()
                        .bg(p.alias_bg_mask_1)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sidebar_open = false;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .h_full()
                        .shadow(cx.theme().elevation_prominent(p.alias_border_l2))
                        .child(self.sidebar(width, true, window, cx)),
                );
        }
        let account_overlay = self
            .account_ui
            .update(cx, |ui, cx| ui.render_shell_overlay(window, cx));
        root.child(account_overlay)
    }
}

#[cfg(test)]
mod settings_composition_tests {
    use super::*;

    #[test]
    fn product_sections_project_the_oracle_roster_order() {
        let registry = SettingsSectionRegistry::new();
        let _registrations = register_product_settings_sections(&registry);
        let rows = registry.rows(Locale::En);
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["general", "models", "plugins", "agent-presets"]
        );
        assert_eq!(
            rows.iter().map(|row| row.order).collect::<Vec<_>>(),
            [0, 10, 15, 20]
        );
    }

    #[test]
    fn account_registration_is_conditional_and_dropped_on_sign_out() {
        let registry = SettingsSectionRegistry::new();
        let _registrations = register_product_settings_sections(&registry);
        assert!(
            !registry
                .rows(Locale::En)
                .iter()
                .any(|row| row.id == "account")
        );
        let account = register_account_settings_section(&registry);
        let rows = registry.rows(Locale::En);
        assert_eq!(rows.first().map(|row| row.id.as_str()), Some("account"));
        assert_eq!(rows.first().map(|row| row.order), Some(-10));
        drop(account);
        assert!(
            !registry
                .rows(Locale::En)
                .iter()
                .any(|row| row.id == "account")
        );
    }
}

struct ShortcutTooltip {
    label: SharedString,
    keys: Vec<String>,
}

impl Render for ShortcutTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let mut root = div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(radius::SM))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .flex()
            .items_center()
            .gap(px(5.0))
            .child(self.label.clone());
        for key in &self.keys {
            root = root.child(
                div()
                    .min_w(px(18.0))
                    .h(px(18.0))
                    .px(px(4.0))
                    .rounded(px(4.0))
                    .border(px(0.5))
                    .border_color(p.alias_border_l2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0))
                    .line_height(px(14.0))
                    .child(key.clone()),
            );
        }
        root
    }
}

struct Tooltip(SharedString);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(radius::SM))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .child(self.0.clone())
    }
}

#[cfg(target_os = "macos")]
fn apply_sidebar_vibrancy_material() {
    use cocoa::appkit::{NSVisualEffectMaterial, NSVisualEffectView, NSWindow};
    use cocoa::base::id;
    use objc::{class, msg_send, sel, sel_impl};

    unsafe {
        let app: id = msg_send![class!(NSApplication), sharedApplication];
        let windows: id = msg_send![app, windows];
        let window_count: usize = msg_send![windows, count];
        for window_index in 0..window_count {
            let window: id = msg_send![windows, objectAtIndex: window_index];
            let content: id = window.contentView();
            if content.is_null() {
                continue;
            }
            let subviews: id = msg_send![content, subviews];
            let view_count: usize = msg_send![subviews, count];
            for view_index in 0..view_count {
                let view: id = msg_send![subviews, objectAtIndex: view_index];
                let is_effect_view: bool =
                    msg_send![view, isKindOfClass: class!(NSVisualEffectView)];
                if is_effect_view {
                    // gpui's generic blurred window uses Selection; Electron's
                    // `vibrancy: "sidebar"` contract requires Sidebar.
                    view.setMaterial_(NSVisualEffectMaterial::Sidebar);
                }
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn apply_sidebar_vibrancy_material() {}

fn open_main_window(runtime: Entity<ChatRuntime>, host_bridge: HostBridge, cx: &mut App) {
    let platform = Platform::current();
    let title = cx.t(ns::COMMON, "brand.localBuild");
    let options = main_window_options(cx, platform, title);
    cx.open_window(options, |window, cx| {
        cx.new(|cx| HarnessShell::new(window, cx, runtime.clone(), host_bridge.clone()))
    })
    .expect("open main window");
    apply_sidebar_vibrancy_material();
}

/// Re-execute this binary after the current process exits. A direct child
/// spawned before quit would forward to the still-running single-instance
/// owner and exit, losing the restart, so on Unix a detached shell waits for
/// this process id to disappear before exec-ing the binary again; elsewhere
/// the child is spawned directly as a best-effort fallback. All streams are
/// detached and the trampoline holds no state beyond the exit wait.
fn spawn_relaunch_trampoline() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    #[cfg(unix)]
    let spawned = {
        let script = format!(
            "while kill -0 {} 2>/dev/null; do sleep 0.2; done; exec \"$0\" \"$@\"",
            std::process::id()
        );
        std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .arg(exe.as_os_str())
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
    };
    #[cfg(not(unix))]
    let spawned = std::process::Command::new(exe.as_os_str())
        .args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if let Err(error) = spawned {
        eprintln!("dsh-gpui: relaunch trampoline spawn failed: {error}");
    }
}

/// Focus or recreate the primary window, never during quit.
fn focus_primary_window(
    launch: &launch::Launch,
    runtime: Entity<ChatRuntime>,
    host_bridge: HostBridge,
    cx: &mut App,
) {
    if launch.is_quitting() {
        return;
    }
    match cx.windows().first().copied() {
        Some(window) => {
            let _ = window.update(cx, |_, window, _| window.activate_window());
        }
        None => open_main_window(runtime, host_bridge, cx),
    }
    cx.activate(true);
}

/// Startup keymap. Escape is deliberately absent: matching gpui actions are
/// dispatched before key-event listeners, so a CloseDrawer binding consumes the
/// fixed Conversation stop sequence before capture routing can observe it.
fn initial_shell_key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("secondary-b", ToggleSidebar, None),
        KeyBinding::new("secondary-n", NewSession, None),
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
        KeyBinding::new("secondary-j", ToggleTerminal, None),
        KeyBinding::new("ctrl-`", NewTerminal, None),
        KeyBinding::new("secondary-shift-f", ToggleFiles, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]
}

fn shell_key_bindings(command_keys: bool) -> Vec<KeyBinding> {
    let mut bindings = Vec::new();
    if command_keys {
        bindings.extend([
            KeyBinding::new("secondary-b", ToggleSidebar, None),
            KeyBinding::new("secondary-n", NewSession, None),
        ]);
    }
    bindings.extend([
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
    ]);
    if command_keys {
        bindings.extend([
            KeyBinding::new("secondary-j", ToggleTerminal, None),
            KeyBinding::new("secondary-t", NewTerminal, None),
            KeyBinding::new("secondary-shift-f", ToggleFiles, None),
        ]);
    }
    bindings.push(KeyBinding::new("cmd-q", Quit, None));
    bindings
}

fn main() {
    let mut launch = match launch::Launch::claim() {
        launch::Startup::Owner(launch) => launch,
        launch::Startup::Forwarded => return,
    };
    let activations = launch.activations();
    let backend_states = launch.backend_states();
    let launch = std::rc::Rc::new(launch);
    let host_bridge = HostBridge {
        backend: launch.backend(),
        backend_error: launch.backend_error(),
        runtime: launch.runtime_handle(),
    };
    // Client services (session controller, composer, streams) spawn tokio
    // tasks from synchronous gpui main-thread calls. Entering the launch
    // runtime gives those spawns a reactor; the tasks still run on the
    // runtime's worker threads, never on the main thread itself.
    let _runtime_context = host_bridge.runtime.enter();
    let runtime_slot: Rc<RefCell<Option<Entity<ChatRuntime>>>> = Rc::new(RefCell::new(None));
    let application = Application::new().with_assets(DshAssets::new());
    let client_storage = terminal::FileKeyValueStorage::new(
        launch::instance_directory().join("client-local-storage.json"),
    );
    let main_selection = main_selection_store(client_storage.clone());
    {
        let launch = launch.clone();
        application.on_open_urls(move |urls| launch.open_urls(urls));
    }
    {
        let launch = launch.clone();
        let runtime_slot = runtime_slot.clone();
        let host_bridge = host_bridge.clone();
        application.on_reopen(move |cx| {
            if cx.windows().is_empty()
                && let Some(runtime) = runtime_slot.borrow().clone()
            {
                focus_primary_window(&launch, runtime, host_bridge.clone(), cx);
            }
        });
    }
    application.run(move |cx: &mut App| {
        let runtime_selection = main_selection.clone();
        let runtime = cx.new(move |_| ChatRuntime {
            main_selection: Some(runtime_selection),
            ..ChatRuntime::default()
        });
        *runtime_slot.borrow_mut() = Some(runtime.clone());
        let system = appearance_from_window(cx.window_appearance());
        dsh_ui_prelude::init(cx, system, Locale::detect());
        cx.bind_keys(initial_shell_key_bindings());
        cx.bind_keys(shell_key_bindings(true));
        {
            let launch = launch.clone();
            cx.on_action(move |_: &Quit, cx| {
                let stopped = launch.quit();
                cx.spawn(async move |cx| {
                    stopped.await;
                    let _ = cx.update(|cx| cx.quit());
                })
                .detach();
            });
        }
        if let Some(mut activations) = activations {
            let launch = launch.clone();
            let runtime = runtime.clone();
            let host_bridge = host_bridge.clone();
            cx.spawn(async move |cx| {
                while activations.recv().await.is_some() {
                    let launch = launch.clone();
                    let runtime = runtime.clone();
                    let host_bridge = host_bridge.clone();
                    if cx
                        .update(|cx| focus_primary_window(&launch, runtime, host_bridge, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        if let Some(mut states) = backend_states {
            let backend = launch.backend();
            let handle = launch.runtime_handle();
            let runtime = runtime.clone();
            let (created_tx, mut created_rx) = tokio::sync::mpsc::unbounded_channel();
            // Capacity-one coalescing channel: the select arm only triggers
            // one `cx.notify()` per receipt, so a queued notification makes
            // further sends redundant and the queue stays count-bounded.
            let (workspace_changed_tx, mut workspace_changed_rx) =
                tokio::sync::mpsc::channel::<()>(1);
            cx.spawn(async move |cx| {
                let mut connecting = false;
                loop {
                    tokio::select! {
                        state = states.recv() => {
                            let Some(state) = state else { break };
                            let ui_state = state.clone();
                            let _ = runtime.update(cx, |runtime, cx| {
                                runtime.backend_revision = runtime.backend_revision.saturating_add(1);
                                if let launch::BackendState::Error { message } = &ui_state {
                                    runtime.error = Some(message.clone());
                                }
                                runtime.backend_state = Some(ui_state);
                                cx.notify();
                            });
                            eprintln!("dsh-gpui: backend {state:?}");
                            if state == launch::BackendState::Ready && !connecting {
                                connecting = true;
                                let Some(backend) = backend.clone() else { continue };
                                let client_storage = client_storage.clone();
                                let main_selection = main_selection.clone();
                                let tx = created_tx.clone();
                                let workspace_changed_tx = workspace_changed_tx.clone();
                                handle.spawn(async move {
                                    let result = async {
                                        let (_, host) = backend.host().ok_or("backend host unavailable")?;
                                        let process = host.process().ok_or("backend process unavailable")?;
                                        let ready = process.ready().await.map_err(|e| e.to_string())?;
                                        let client = remote::HostUnaryClient::new(
                                            ready.url,
                                            ready.authentication_cookie,
                                        );
                                        let workspace_remote =
                                            remote::NativeWorkspaceRemote::new(client.clone());
                                        let workspaces = Arc::new(
                                            workspace_api::ClientWorkspaceModel::new(Arc::new(workspace_remote)),
                                        );
                                        let workspace_notify = workspace_changed_tx.clone();
                                        let workspace_subscription = workspaces.subscribe_owned(Arc::new(move || {
                                            let _ = workspace_notify.try_send(());
                                        }));
                                        let follow = remote::NativeWorkspaceFollowControl::start(
                                            client.clone(),
                                            workspaces.clone(),
                                        );
                                        let terminal_remote = Arc::new(remote::NativeTerminalRemote::new(client.clone()));
                                        let terminal_storage = client_storage;
                                        let terminals = ClientTerminals::start(terminal_remote, terminal_storage);
                                        let remotes = remote::native_session_remotes(client.base_url(), client.cookie());
                                        let sessions = ClientSessions::new(remotes);
                                        let session_control = remote::NativeSessionControl::start(
                                            client.clone(),
                                            sessions.clone(),
                                        );
                                        // Startup restoration is arbitration over two asynchronous
                                        // baselines. Like the oracle's watchNavigation reconcile, no
                                        // fixed grace interval may substitute for readiness: a relaunch
                                        // whose Workspace frame arrives later still restores the real
                                        // registry instead of manufacturing an ungrouped Session.
                                        let mut workspace_startup_invalidations = workspaces.invalidations();
                                        let (session_startup_tx, mut session_startup_invalidations) =
                                            tokio::sync::watch::channel(0_u64);
                                        let startup_session_list_subscription = sessions.subscribe_list(Arc::new(move || {
                                            session_startup_tx.send_modify(|revision| {
                                                *revision = revision.wrapping_add(1);
                                            });
                                        }));
                                        loop {
                                            let workspace_ready = matches!(
                                                workspaces.snapshot().phase,
                                                WorkspaceListPhase::Ready
                                            );
                                            let sessions_ready = matches!(
                                                sessions.list_snapshot().phase,
                                                api::SessionListPhase::Ready
                                            );
                                            if workspace_ready && sessions_ready {
                                                break;
                                            }
                                            tokio::select! {
                                                changed = workspace_startup_invalidations.changed() => {
                                                    if changed.is_err() { break }
                                                }
                                                changed = session_startup_invalidations.changed() => {
                                                    if changed.is_err() { break }
                                                }
                                                // The poll is only a missed-notification backstop; it
                                                // never makes an unready projection eligible.
                                                _ = tokio::time::sleep(std::time::Duration::from_millis(250)) => {}
                                            }
                                        }
                                        drop(startup_session_list_subscription);
                                        let mut snapshot = workspaces.snapshot();
                                        let session_list = sessions.list_snapshot();
                                        let saved_selection = startup_saved_selection(
                                            &main_selection.get_snapshot(),
                                            &snapshot,
                                            &session_list,
                                        );
                                        let (id, hint) = if let Some(saved) = saved_selection {
                                            match saved {
                                                StartupSavedSelection::Session(session_id) => {
                                                    let hint = hint_for_workspace_session(
                                                        &snapshot,
                                                        &session_list,
                                                        &session_id,
                                                    );
                                                    (session_id, hint)
                                                }
                                                StartupSavedSelection::WorkspaceBlank {
                                                    workspace_id,
                                                    session_id,
                                                } => {
                                                    let hint = restore_workspace_blank_session(
                                                        sessions.clone(),
                                                        workspaces.clone(),
                                                        workspace_id,
                                                        session_id,
                                                    )
                                                    .await?;
                                                    (hint.session_id.clone(), Some(hint))
                                                }
                                            }
                                        } else {
                                            if snapshot.items.is_empty() && session_list.ids.is_empty() {
                                                let initialized = workspaces.initialize_default(None).await;
                                                if let workspace_api::RemoteResult::Err(error) = initialized {
                                                    Err(format!("{}: {}", error.code, error.message))?
                                                }
                                                snapshot = workspaces.snapshot();
                                            }
                                            let target = recent_workspace_id(&snapshot.items, &session_list);
                                            if let Some(target) = target {
                                                let hint = connect_workspace_session(
                                                    sessions.clone(),
                                                    workspaces.clone(),
                                                    target,
                                                    None,
                                                )
                                                .await?;
                                                (hint.session_id.clone(), Some(hint))
                                            } else {
                                                let cwd = std::env::current_dir()
                                                    .ok()
                                                    .map(|path| path.display().to_string());
                                                let id = sessions
                                                    .create(api::SessionCreateRequest {
                                                        workspace_id: None,
                                                        cwd,
                                                        session_id: None,
                                                        agent_preset: None,
                                                    })
                                                    .await
                                                    .map_err(|error| error.to_string())?;
                                                (id, None)
                                            }
                                        };
                                        Ok::<_, String>((
                                            sessions,
                                            workspaces,
                                            follow,
                                            session_control,
                                            workspace_subscription,
                                            id,
                                            terminals,
                                            client,
                                            hint,
                                            tokio::runtime::Handle::current(),
                                        ))
                                    }
                                    .await;
                                    let _ = tx.send(result);
                                });
                            }
                        }
                        workspace_changed = workspace_changed_rx.recv() => {
                            if workspace_changed.is_some() {
                                let _ = runtime.update(cx, |_, cx| cx.notify());
                            }
                        }
                        created = created_rx.recv() => {
                            let Some(result) = created else { break };
                            match result {
                                Ok((
                                    sessions,
                                    workspaces,
                                    follow,
                                    session_control,
                                    workspace_subscription,
                                    id,
                                    terminals,
                                    client,
                                    hint,
                                    host_runtime,
                                )) => {
                                    let mut workspace_invalidations = workspaces.invalidations();
                                    let (session_list_tx, mut session_list_invalidations) =
                                        tokio::sync::watch::channel(0_u64);
                                    let session_list_subscription = sessions.subscribe_list(Arc::new(move || {
                                        session_list_tx.send_modify(|revision| {
                                            *revision = revision.wrapping_add(1);
                                        });
                                    }));
                                    let sessions_for_runtime = sessions.clone();
                                    let terminals_for_runtime = terminals.clone();
                                    let _ = runtime.update(cx, |runtime, cx| {
                                        runtime.workspaces = Some(workspaces);
                                        runtime.workspace_follow = Some(follow);
                                        runtime.session_control = Some(session_control);
                                        runtime.workspace_subscription = Some(workspace_subscription);
                                        runtime.session_client = Some(client);
                                        runtime.host_runtime = Some(host_runtime);
                                        runtime.sessions = Some(sessions_for_runtime);
                                        runtime.terminals = Some(terminals_for_runtime);
                                        runtime.session_list_subscription = Some(session_list_subscription);
                                        runtime.error = None;
                                        cx.notify();
                                    });
                                    let runtime_for_invalidations = runtime.clone();
                                    cx.spawn(async move |cx| {
                                        loop {
                                            let workspace_changed = workspace_invalidations.changed();
                                            let sessions_changed = session_list_invalidations.changed();
                                            tokio::pin!(workspace_changed, sessions_changed);
                                            let alive = tokio::select! {
                                                changed = &mut workspace_changed => changed.is_ok(),
                                                changed = &mut sessions_changed => changed.is_ok(),
                                            };
                                            if !alive {
                                                break;
                                            }
                                            if runtime_for_invalidations
                                                .update(cx, |_, cx| cx.notify())
                                                .is_err()
                                            {
                                                break;
                                            }
                                        }
                                    })
                                    .detach();
                                    let _ = cx.update(|cx| {
                                        install_session_runtime(
                                            runtime.clone(),
                                            sessions,
                                            terminals,
                                            id,
                                            hint,
                                            cx,
                                        )
                                    });
                                }
                                Err(error) => {
                                    let _ = runtime.update(cx, |runtime, cx| {
                                        runtime.error = Some(error);
                                        cx.notify();
                                    });
                                }
                            }
                        }
                    }
                }
            })
            .detach();
        }
        launch.start_backend();
        open_main_window(runtime.clone(), host_bridge.clone(), cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod permission_settings_tests {
    use super::*;

    fn preset(value: &str) -> Value {
        json!({
            "value": value,
            "name": value,
            "description": format!("{value} preset"),
        })
    }

    #[test]
    fn permission_catalog_parse_preserves_host_options_and_default() {
        let catalog = parse_permission_catalog(json!({
            "options": [preset("read-only"), preset("workspace-write"), preset("danger-full-access"), preset("auto")],
            "defaultOptions": [preset("read-only"), preset("workspace-write"), preset("danger-full-access")],
            "defaultPreset": "workspace-write",
        }))
        .expect("valid permission catalog");
        assert_eq!(catalog.session_options.len(), 4);
        assert_eq!(catalog.default_options.len(), 3);
        assert_eq!(catalog.default_preset, "workspace-write");
        assert_eq!(
            catalog.default_options[2].label(|key| match key {
                "preset.fullAccess" => Some("Full access".into()),
                _ => None,
            }),
            "Full access"
        );
    }

    #[test]
    fn permission_catalog_parse_enforces_count_and_text_budgets() {
        let mut options = Vec::new();
        for index in 0..65 {
            options.push(preset(&format!("preset-{index}")));
        }
        let error = parse_permission_catalog(json!({
            "options": options,
            "defaultOptions": [preset("read-only")],
            "defaultPreset": "read-only",
        }))
        .expect_err("option count is bounded");
        assert!(error.contains("memory budget"));

        let mut long = preset("read-only");
        long["name"] = json!("x".repeat(4097));
        let error = parse_permission_catalog(json!({
            "options": [long.clone()],
            "defaultOptions": [long],
            "defaultPreset": "read-only",
        }))
        .expect_err("long preset text is bounded");
        assert!(error.contains("memory budget"));
    }

    #[test]
    fn permission_mutation_write_carries_namespace_path_value_and_revision() {
        let args = permission_mutation_args(&PermissionMutation {
            preset: "danger-full-access".into(),
            settings_revision: Some(17),
        });
        assert_eq!(
            args,
            json!({
                "ns": "permission",
                "ops": [{ "op": "set", "path": ["defaultPreset"], "value": "danger-full-access" }],
                "expectedRevision": 17,
            })
        );
    }

    #[test]
    fn welcome_acknowledgement_write_uses_exact_settings_wire_object() {
        let args = settings_mutate_args(
            WELCOME_NOTICE_SETTINGS_NAMESPACE,
            json!([{ "op": "set", "path": [WELCOME_NOTICE_ACK_FIELD], "value": WELCOME_NOTICE_VERSION }]),
            Some(23),
        );
        assert_eq!(
            args,
            json!({
                "ns": "ui-settings-general",
                "ops": [{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1" }],
                "expectedRevision": 23,
            })
        );
    }

    #[test]
    fn settings_mutate_write_uses_named_wire_object_and_omits_unfenced_revision() {
        assert_eq!(
            settings_mutate_args(
                "ui-settings-general",
                json!([{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1" }]),
                None,
            ),
            json!({
                "ns": "ui-settings-general",
                "ops": [{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1" }],
            })
        );
    }

    #[test]
    fn positional_settings_mutate_projects_exact_typert_wire_names() {
        let args = positional_rpc_args(
            "settings/mutate",
            vec![
                json!("ui-settings-general"),
                json!([{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1" }]),
                json!(7),
            ],
        )
        .expect("settings mutate projection");
        assert_eq!(
            args,
            json!({
                "ns": "ui-settings-general",
                "ops": [{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1" }],
                "expectedRevision": 7,
            })
        );
    }

    #[test]
    fn positional_describe_projects_empty_object_not_array() {
        assert_eq!(
            positional_rpc_args("settings/describe", Vec::new()).expect("describe projection"),
            json!({})
        );
    }

    #[test]
    fn unmapped_positional_rpc_fails_before_transport() {
        let error = positional_rpc_args("unknown/positional", vec![json!(1)])
            .expect_err("unmapped positional calls are rejected");
        assert!(error.message.contains("no wire-name projection"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboarding_completion_applies_oracle_preference_rules() {
        // Oracle `finish`: office completions collapse to compact without
        // developer tools, development completions keep the chosen process and
        // enable detailed usage plus developer tools, skips stay standard.
        assert_eq!(
            derive_onboarding_completion("completed", Some("office"), Some("detailed")),
            ("compact".to_owned(), "compact".to_owned(), false)
        );
        assert_eq!(
            derive_onboarding_completion("completed", Some("development"), Some("detailed")),
            ("detailed".to_owned(), "detailed".to_owned(), true)
        );
        assert_eq!(
            derive_onboarding_completion("skipped", Some("office"), Some("detailed")),
            ("standard".to_owned(), "compact".to_owned(), false)
        );
    }

    #[test]
    fn composer_submission_body_preserves_exact_nonempty_draft_text() {
        assert_eq!(composer_submission_body("  \n\t"), None);
        assert_eq!(
            composer_submission_body("  hello  \n"),
            Some("  hello  \n".to_owned())
        );
    }

    #[test]
    fn composer_attachment_state_mirrors_upload_and_inline_readiness() {
        let mut attachment = NativeComposerAttachment {
            id: "a".into(),
            path: std::path::PathBuf::from("/tmp/a.png"),
            name: "a.png".into(),
            bytes: 3,
            media_type: Some("image/png".into()),
            image: true,
            receipt_id: None,
            inline: false,
            uploading: true,
            progress: Some(0.25),
            failure: None,
        };
        assert!(matches!(
            attachment.upload_state(),
            Upload::Loading(Some(progress)) if (progress - 0.25).abs() < f32::EPSILON
        ));
        assert!(!attachment.ready());
        attachment.uploading = false;
        attachment.progress = None;
        attachment.receipt_id = Some("receipt".into());
        assert!(attachment.ready());
        assert!(matches!(attachment.upload_state(), Upload::Ready));

        let inline = NativeComposerAttachment {
            id: "b".into(),
            path: std::path::PathBuf::from("/tmp/b.png"),
            name: "b.png".into(),
            bytes: 3,
            media_type: Some("image/png".into()),
            image: true,
            receipt_id: None,
            inline: true,
            uploading: false,
            progress: None,
            failure: None,
        };
        assert!(inline.ready());
        assert!(matches!(inline.upload_state(), Upload::Ready));
    }

    #[gpui::test]
    async fn shell_hero_composer_layout_uses_conversation_width(cx: &mut gpui::TestAppContext) {
        let tokio_runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
        cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Light, Locale::En));
        let runtime = cx.update(|cx| cx.new(|_| ChatRuntime::default()));
        let host_bridge = HostBridge {
            backend: None,
            backend_error: None,
            runtime: tokio_runtime.handle().clone(),
        };
        let (view, cx) = cx.add_window_view(|window, cx| {
            HarnessShell::new(window, cx, runtime.clone(), host_bridge.clone())
        });
        view.update(cx, |this, cx| {
            // The right dock intentionally only opens against a live session,
            // so the harness binds one before applying right-panel pressure.
            this.runtime.update(cx, |runtime, _| {
                runtime.active_session_id = Some(api::SessionId::new("test-session"));
            });
            this.composer.update(cx, |bar, cx| {
                bar.editor().update(cx, |input, cx| {
                    input.set_draft(
                        Draft::new("abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz"),
                        cx,
                    );
                });
            });
            this.right_sidebar.update(cx, |view, _| {
                if !view.controller.is_expanded() {
                    view.controller.toggle_expanded();
                }
            });
        });
        cx.run_until_parked();
        let mut mismatches = Vec::new();
        for width in [1280.0, 1024.0, 800.0, 640.0, 500.0, 400.0] {
            cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(800.0)));
            cx.run_until_parked();
            let card = cx
                .debug_bounds("composer-card")
                .expect("composer card bounds");
            let input = cx
                .debug_bounds("composer-input-surface")
                .expect("composer input bounds");
            let card_width = f32::from(card.size.width);
            let input_width = f32::from(input.size.width);
            let input_height = f32::from(input.size.height);
            let column_width = cx
                .debug_bounds("conversation-column")
                .map(|bounds| f32::from(bounds.size.width))
                .expect("conversation column bounds");
            let axis = dsh_client_ui_conversation::units::u119c::conversation_width_axis(
                column_width,
                None,
                false,
            );
            let expected_card = (column_width - 2.0 * axis.side_clearance)
                .min(axis.composer_card_max_width)
                .max(0.0);
            if (card_width - expected_card).abs() > 1.0 {
                mismatches.push(format!(
                    "viewport {width}: card {card_width} expected {expected_card} column {column_width}"
                ));
            }
            assert!(
                input_width >= card_width - cm::SCROLL_MARGIN_RIGHT - 1.0
                    && input_width <= card_width,
                "viewport {width}: input width {input_width} should fill card width {card_width}"
            );
            assert!(
                input_height < 180.0,
                "viewport {width}: horizontal wrapping should avoid a single-character column, got height {input_height} at width {input_width}"
            );
        }
        assert!(
            mismatches.is_empty(),
            "composer card width should track the conversation column: {}",
            mismatches.join("; ")
        );
    }

    fn addressed_subagent(mode: api::SubagentMode) -> api::SubagentAddress {
        api::SubagentAddress {
            parent_session_id: api::SessionId::new("parent"),
            child_session_id: api::SessionId::new("child"),
            mode,
        }
    }

    #[test]
    fn busy_enter_setting_defaults_to_queue() {
        assert_eq!(busy_enter_preference(None), InputSubmitMode::Queue);
        assert_eq!(
            busy_enter_preference(Some(&json!("steer"))),
            InputSubmitMode::Steer
        );
        assert_eq!(
            busy_enter_preference(Some(&json!("queue"))),
            InputSubmitMode::Queue
        );
    }

    #[test]
    fn submission_matrix_matches_busy_gesture_semantics() {
        use ComposerSubmitGesture::{Accelerated, Enter};
        use InputSubmitMode::{Queue, Steer};
        for preferred in [Queue, Steer] {
            for gesture in [Enter, Accelerated] {
                assert_eq!(
                    resolve_submit_mode(preferred, false, gesture, true),
                    Queue,
                    "idle submissions always use followup/queue admission"
                );
            }
        }
        assert_eq!(resolve_submit_mode(Queue, true, Enter, true), Queue);
        assert_eq!(resolve_submit_mode(Queue, true, Accelerated, true), Steer);
        assert_eq!(resolve_submit_mode(Steer, true, Enter, true), Steer);
        assert_eq!(resolve_submit_mode(Steer, true, Accelerated, true), Queue);
    }

    #[test]
    fn steering_capability_matches_subagent_mode() {
        let continuable = addressed_subagent(api::SubagentMode::Continuable);
        assert!(composer_steering_available(Some(&continuable)));
        assert!(composer_steering_available(None));
        for mode in [
            api::SubagentMode::OneShot,
            api::SubagentMode::Unknown,
            api::SubagentMode::External,
        ] {
            assert!(
                !composer_steering_available(Some(&addressed_subagent(mode))),
                "{mode:?} must degrade to followup/queue admission"
            );
        }
    }

    #[test]
    fn input_mode_maps_to_the_host_wire_mode_without_relabeling() {
        assert_eq!(
            composer_prompt_mode(InputSubmitMode::Queue),
            PromptMode::Queue
        );
        assert_eq!(
            composer_prompt_mode(InputSubmitMode::Steer),
            PromptMode::Steer
        );
    }

    fn session_summary(id: &str, cwd: Option<&str>) -> api::ClientSessionSummary {
        api::ClientSessionSummary {
            id: api::SessionId::new(id),
            title: None,
            display_title: id.to_owned(),
            cwd: cwd.map(str::to_owned),
            parent_id: None,
            origin: None,
            format_status: None,
            running: false,
            retained_by: HashMap::new(),
            blank: false,
            updated_at: 0,
            projection_values: None,
        }
    }

    fn session_list(summaries: Vec<api::ClientSessionSummary>) -> api::SessionListState {
        let ids = summaries.iter().map(|summary| summary.id.clone()).collect();
        let by_id = summaries
            .into_iter()
            .map(|summary| (summary.id.clone(), summary))
            .collect();
        api::SessionListState {
            ids,
            by_id,
            phase: api::SessionListPhase::Ready,
            projections_by_session: HashMap::new(),
        }
    }

    fn workspace(id: &str, path: &str, session_ids: &[&str]) -> workspace_api::WorkspaceView {
        workspace_api::WorkspaceView {
            workspace_id: id.to_owned(),
            path: path.to_owned(),
            title: id.to_owned(),
            session_ids: session_ids.iter().map(|id| (*id).to_owned()).collect(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            updated_at: "2026-01-01T00:00:00Z".to_owned(),
        }
    }

    fn workspace_snapshot(
        items: Vec<workspace_api::WorkspaceView>,
    ) -> workspace_api::WorkspaceSnapshot {
        workspace_api::WorkspaceSnapshot {
            items,
            archived_session_ids: Vec::new(),
            pinned_session_ids: Vec::new(),
            state: workspace_api::WorkspaceLoadState::Idle,
            phase: workspace_api::WorkspaceListPhase::Ready,
            error: None,
        }
    }

    fn saved_selection(id: &str) -> MainSelection {
        MainSelection {
            session_id: Some(api::SessionId::new(id)),
            subagent_address: None,
        }
    }

    #[test]
    fn startup_saved_nonblank_session_selects_before_workspace_blank_creation() {
        let mut summary = session_summary("prior", Some("/workspace-a"));
        summary.blank = false;
        let sessions = session_list(vec![summary]);
        let workspaces =
            workspace_snapshot(vec![workspace("workspace-a", "/workspace-a", &["prior"])]);

        assert_eq!(
            startup_saved_selection(&saved_selection("prior"), &workspaces, &sessions),
            Some(StartupSavedSelection::Session(api::SessionId::new("prior")))
        );
    }

    #[test]
    fn startup_saved_workspace_blank_restores_through_named_blank_claim() {
        let mut summary = session_summary("blank", Some("/workspace-a"));
        summary.blank = true;
        let sessions = session_list(vec![summary]);
        let workspaces =
            workspace_snapshot(vec![workspace("workspace-a", "/workspace-a", &["blank"])]);

        assert_eq!(
            startup_saved_selection(&saved_selection("blank"), &workspaces, &sessions),
            Some(StartupSavedSelection::WorkspaceBlank {
                workspace_id: "workspace-a".to_owned(),
                session_id: api::SessionId::new("blank"),
            })
        );
    }

    #[test]
    fn startup_saved_ungrouped_blank_selects_directly() {
        let mut summary = session_summary("ungrouped-blank", Some("/elsewhere"));
        summary.blank = true;
        let sessions = session_list(vec![summary]);
        let workspaces = workspace_snapshot(vec![workspace("workspace-a", "/workspace-a", &[])]);

        assert_eq!(
            startup_saved_selection(&saved_selection("ungrouped-blank"), &workspaces, &sessions),
            Some(StartupSavedSelection::Session(api::SessionId::new(
                "ungrouped-blank"
            )))
        );
    }

    #[test]
    fn startup_saved_workspace_blank_falls_back_when_archived_or_moved() {
        let mut summary = session_summary("blank", Some("/elsewhere"));
        summary.blank = true;
        let sessions = session_list(vec![summary]);
        let mut workspaces =
            workspace_snapshot(vec![workspace("workspace-a", "/workspace-a", &["blank"])]);
        assert_eq!(
            startup_saved_selection(&saved_selection("blank"), &workspaces, &sessions),
            None,
            "a cwd mismatch is no longer the Workspace blank"
        );

        let mut summary = session_summary("blank", Some("/workspace-a"));
        summary.blank = true;
        let sessions = session_list(vec![summary]);
        workspaces.archived_session_ids.push("blank".to_owned());
        assert_eq!(
            startup_saved_selection(&saved_selection("blank"), &workspaces, &sessions),
            None,
            "an archived row is not openable as the Workspace blank"
        );
    }

    #[test]
    fn file_workspace_target_prefers_session_cwd_over_registered_membership() {
        let session_id = api::SessionId::new("session-a");
        let sessions = session_list(vec![session_summary("session-a", Some("/elsewhere"))]);
        let snapshot = workspace_snapshot(vec![workspace(
            "workspace-a",
            "/workspace-a",
            &["session-a"],
        )]);

        assert_eq!(
            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
            FileWorkspaceTarget::Rooted {
                key: "cwd:/elsewhere".to_owned(),
                path: "/elsewhere".to_owned(),
            }
        );
    }

    #[test]
    fn file_workspace_target_uses_registered_membership_without_session_cwd() {
        let session_id = api::SessionId::new("session-a");
        let sessions = session_list(vec![session_summary("session-a", None)]);
        let snapshot = workspace_snapshot(vec![workspace(
            "workspace-a",
            "/workspace-a",
            &["session-a"],
        )]);

        assert_eq!(
            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
            FileWorkspaceTarget::Rooted {
                key: "workspace:workspace-a".to_owned(),
                path: "/workspace-a".to_owned(),
            }
        );
    }

    #[test]
    fn file_workspace_target_uses_matching_workspace_for_unattached_cwd() {
        let session_id = api::SessionId::new("session-a");
        let sessions = session_list(vec![session_summary("session-a", Some("/workspace-a"))]);
        let snapshot = workspace_snapshot(vec![workspace("workspace-a", "/workspace-a", &[])]);

        assert_eq!(
            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
            FileWorkspaceTarget::Rooted {
                key: "workspace:workspace-a".to_owned(),
                path: "/workspace-a".to_owned(),
            }
        );
    }

    #[test]
    fn file_workspace_target_follows_session_cwd_outside_the_registry() {
        let session_id = api::SessionId::new("session-a");
        let sessions = session_list(vec![session_summary("session-a", Some("/session-cwd"))]);
        let snapshot = workspace_snapshot(vec![workspace("workspace-a", "/workspace-a", &[])]);

        assert_eq!(
            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
            FileWorkspaceTarget::Rooted {
                key: "cwd:/session-cwd".to_owned(),
                path: "/session-cwd".to_owned(),
            }
        );
    }

    #[test]
    fn file_workspace_target_prefers_projected_working_directory() {
        let session_id = api::SessionId::new("session-a");
        let mut sessions = session_list(vec![session_summary("session-a", Some("/original-cwd"))]);
        let mut values = BTreeMap::new();
        values.insert(
            "workingDirectory".to_owned(),
            serde_json::Value::String("/current-cwd".to_owned()),
        );
        sessions.projections_by_session.insert(
            session_id.clone(),
            api::SessionProjectionSnapshot {
                values,
                state: api::ProjectionLoadState::Ready,
                error: None,
            },
        );
        let snapshot = workspace_snapshot(Vec::new());

        assert_eq!(
            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
            FileWorkspaceTarget::Rooted {
                key: "cwd:/current-cwd".to_owned(),
                path: "/current-cwd".to_owned(),
            }
        );
    }

    #[test]
    fn file_workspace_target_waits_for_an_unknown_session_catalog_row() {
        let session_id = api::SessionId::new("session-a");
        let sessions = session_list(Vec::new());
        let snapshot = workspace_snapshot(Vec::new());

        assert_eq!(
            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
            FileWorkspaceTarget::Unresolved
        );
    }

    #[test]
    fn file_workspace_target_uses_manual_fallback_without_session_cwd() {
        let session_id = api::SessionId::new("session-a");
        let sessions = session_list(vec![session_summary("session-a", None)]);
        let snapshot = workspace_snapshot(Vec::new());

        assert_eq!(
            file_workspace_target_for_session(Some(&snapshot), &sessions, None),
            FileWorkspaceTarget::Manual
        );
        assert_eq!(
            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
            FileWorkspaceTarget::Manual
        );
    }

    #[test]
    fn file_workspace_target_uses_creation_hint_before_membership_arrives() {
        let session_id = api::SessionId::new("session-a");
        let sessions = session_list(vec![session_summary("session-a", None)]);
        let snapshot = workspace_snapshot(Vec::new());
        let hint = WorkspaceSessionHint {
            session_id: session_id.clone(),
            workspace_id: "workspace-a".to_owned(),
            path: "/workspace-a".to_owned(),
        };

        assert_eq!(
            file_workspace_target_with_hint(
                Some(&hint),
                Some(&snapshot),
                &sessions,
                Some(&session_id),
            ),
            FileWorkspaceTarget::Rooted {
                key: "workspace:workspace-a".to_owned(),
                path: "/workspace-a".to_owned(),
            }
        );
    }

    #[test]
    fn file_workspace_target_hint_yields_to_session_cwd() {
        let session_id = api::SessionId::new("session-a");
        let sessions = session_list(vec![session_summary("session-a", Some("/current-cwd"))]);
        let snapshot = workspace_snapshot(Vec::new());
        let hint = WorkspaceSessionHint {
            session_id: session_id.clone(),
            workspace_id: "workspace-a".to_owned(),
            path: "/workspace-a".to_owned(),
        };

        assert_eq!(
            file_workspace_target_with_hint(
                Some(&hint),
                Some(&snapshot),
                &sessions,
                Some(&session_id),
            ),
            FileWorkspaceTarget::Rooted {
                key: "cwd:/current-cwd".to_owned(),
                path: "/current-cwd".to_owned(),
            }
        );
    }

    #[test]
    fn session_list_projection_keeps_current_blank_visible_with_completed_same_title_row() {
        let completed_id = api::SessionId::new("session-completed");
        let blank_id = api::SessionId::new("session-blank");
        let mut completed = session_summary("session-completed", Some("/workspace-a"));
        completed.retained_by.insert("mainView".to_owned(), 1);
        let mut blank = session_summary("session-blank", Some("/workspace-a"));
        blank.blank = true;
        // Recency alone would put the completed row first; the current blank
        // placeholder still pins ahead of it exactly as the oracle tree does.
        completed.updated_at = 200;
        blank.updated_at = 100;
        let list = session_list(vec![completed, blank]);

        let projected = ui_session_list(&list, Some(&blank_id));

        assert_eq!(
            projected.main_session_id(),
            Some(&"session-blank".to_owned())
        );
        assert!(
            !projected
                .by_id
                .get(completed_id.as_str())
                .expect("completed row")
                .main_view_retained()
        );
        let workspaces = vec![ui_workspace_model::WorkspaceView {
            workspace_id: "workspace-a".to_owned(),
            path: "/workspace-a".to_owned(),
            title: "default-workspace".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            session_ids: vec!["session-completed".to_owned(), "session-blank".to_owned()],
        }];
        let groups = dsh_client_ui_workspace::units::u163a::tree::derive_groups(
            &projected,
            &workspaces,
            &dsh_client_ui_workspace::units::u163a::tree::SessionRowState::default(),
            &ui_workspace_model::SessionStatuses::new(),
            &dsh_client_ui_workspace::units::u163a::tree::TreeView {
                expanded_groups: vec!["workspace-a".to_owned()],
                ungrouped_order: None,
            },
        );
        assert_eq!(groups[0].session_count, 2);
        let rows = groups[0]
            .sessions
            .iter()
            .map(|row| (row.id.as_str(), row.blank))
            .collect::<Vec<_>>();
        assert_eq!(
            rows,
            vec![("session-blank", true), ("session-completed", false)]
        );
    }

    fn unsupported_remote<T>() -> api::RemoteResult<T> {
        Err(api::RemoteFailure::internal("unsupported test remote"))
    }

    #[derive(Default)]
    struct RecordingSessionNamespace {
        prompt: std::sync::Mutex<Option<api::SessionPromptRequest>>,
    }

    #[async_trait]
    impl api::SessionNamespace for RecordingSessionNamespace {
        async fn prompt(
            &self,
            request: api::SessionPromptRequest,
            _signal: Option<api::CancelToken>,
        ) -> api::RemoteResult<api::SessionPromptValue> {
            *self.prompt.lock().expect("prompt lock poisoned") = Some(request);
            Ok(api::SessionPromptValue { accepted: true })
        }

        async fn attachment(
            &self,
            _request: api::SessionAttachmentRequest,
        ) -> api::RemoteResult<api::SessionAttachmentValue> {
            unsupported_remote()
        }

        async fn update_queue(
            &self,
            _request: api::SessionUpdateQueueRequest,
        ) -> api::RemoteResult<api::SessionUpdateQueueValue> {
            unsupported_remote()
        }

        async fn cancel(
            &self,
            _request: api::SessionCancelRequest,
        ) -> api::RemoteResult<api::SessionCancelValue> {
            unsupported_remote()
        }

        async fn rename(
            &self,
            _request: api::SessionRenameRequest,
        ) -> api::RemoteResult<api::SessionRenameValue> {
            unsupported_remote()
        }

        async fn list(
            &self,
            _request: api::SessionListRequest,
        ) -> api::RemoteResult<api::SessionListValue> {
            unsupported_remote()
        }

        async fn search(
            &self,
            _request: api::SessionSearchRequest,
            _signal: Option<api::CancelToken>,
        ) -> api::RemoteResult<api::SessionSearchValue> {
            unsupported_remote()
        }

        async fn create(
            &self,
            _request: api::SessionCreateRequest,
        ) -> api::RemoteResult<api::SessionCreateValue> {
            unsupported_remote()
        }

        async fn fork(
            &self,
            _request: api::SessionForkRequest,
        ) -> api::RemoteResult<api::SessionForkValue> {
            unsupported_remote()
        }

        async fn projections(
            &self,
            _request: api::SessionProjectionsRequest,
            _signal: Option<api::CancelToken>,
        ) -> api::RemoteResult<Option<api::SessionProjectionsValue>> {
            unsupported_remote()
        }
    }

    struct UnusedSubagents;

    #[async_trait]
    impl api::SubagentsNamespace for UnusedSubagents {
        async fn prompt(
            &self,
            _request: api::remote::SubagentPromptRequest,
            _signal: Option<api::CancelToken>,
        ) -> api::RemoteResult<()> {
            unsupported_remote()
        }

        async fn interrupt_by_user(
            &self,
            _child_session_id: api::SessionId,
        ) -> api::RemoteResult<()> {
            unsupported_remote()
        }
    }

    struct UnusedCommands;

    #[async_trait]
    impl api::CommandsNamespace for UnusedCommands {
        async fn execute(
            &self,
            _session_id: api::SessionId,
            _line: String,
            _args: Vec<Value>,
        ) -> api::RemoteResult<Option<Value>> {
            unsupported_remote()
        }
    }

    struct UnusedEventStream;

    #[async_trait]
    impl api::SessionEventStream for UnusedEventStream {
        async fn open(&self, _options: api::remote::SessionPageOptions) -> api::RemoteResult<()> {
            unsupported_remote()
        }

        async fn prepend(
            &self,
            _options: api::remote::SessionPrependOptions,
        ) -> api::RemoteResult<()> {
            unsupported_remote()
        }

        fn buffer_older(
            &self,
            _entries: Vec<api::SessionEventLikeEntry>,
            _first_seq: i64,
            _has_more: bool,
        ) {
        }

        fn restart(&self) {}

        async fn dispose(&self) {}
    }

    struct UnusedEventStreams;

    impl api::SessionEventStreamFactory for UnusedEventStreams {
        fn create(
            &self,
            _address: api::SessionAddress,
            _publish: api::remote::JournalListener,
            _failed: api::remote::StreamFailureListener,
        ) -> Arc<dyn api::SessionEventStream> {
            Arc::new(UnusedEventStream)
        }
    }

    struct ReplayEventStream {
        publish: api::remote::JournalListener,
        entry: api::SessionWireEvent,
        disposed: Arc<AtomicU64>,
    }

    #[async_trait]
    impl api::SessionEventStream for ReplayEventStream {
        async fn open(&self, _options: api::remote::SessionPageOptions) -> api::RemoteResult<()> {
            (self.publish)(api::remote::SessionJournalChange::Replace {
                entries: vec![api::SessionEventLikeEntry::Event(self.entry.clone())],
                has_more: false,
                projections: None,
                assistant_stream: None,
            });
            Ok(())
        }

        async fn prepend(
            &self,
            _options: api::remote::SessionPrependOptions,
        ) -> api::RemoteResult<()> {
            unsupported_remote()
        }

        fn buffer_older(
            &self,
            _entries: Vec<api::SessionEventLikeEntry>,
            _first_seq: i64,
            _has_more: bool,
        ) {
        }

        fn restart(&self) {}

        async fn dispose(&self) {
            self.disposed.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct ReplayEventStreams {
        entry: api::SessionWireEvent,
        disposed: Arc<AtomicU64>,
    }

    impl api::SessionEventStreamFactory for ReplayEventStreams {
        fn create(
            &self,
            _address: api::SessionAddress,
            publish: api::remote::JournalListener,
            _failed: api::remote::StreamFailureListener,
        ) -> Arc<dyn api::SessionEventStream> {
            Arc::new(ReplayEventStream {
                publish,
                entry: self.entry.clone(),
                disposed: Arc::clone(&self.disposed),
            })
        }
    }

    fn replay_wire_event() -> api::SessionWireEvent {
        api::SessionWireEvent {
            event_type: "user/message".to_owned(),
            seq: 10,
            time: 1000,
            data: json!({
                "turn": 1,
                "step": 1,
                "message": {
                    "role": "user",
                    "content": [{"type":"text","text":"restored user prompt"}],
                    "id": "user-1"
                }
            }),
            ignorable: None,
            source_event_seqs: None,
            surface_op: Some(json!("append")),
        }
    }

    #[tokio::test]
    async fn composer_prompt_admission_sends_registered_echo_identity_and_text() {
        let namespace = Arc::new(RecordingSessionNamespace::default());
        let session = api::Session::new(
            api::SessionId::new("session-a"),
            api::SessionRemotes {
                session: namespace.clone(),
                subagents: Arc::new(UnusedSubagents),
                commands: Arc::new(UnusedCommands),
                event_streams: Arc::new(UnusedEventStreams),
            },
            api::SessionOptions::default(),
        );
        let mut runtime = ChatRuntime::default();
        runtime.session = Some(session.clone());
        runtime.session_generation = 1;
        let submission = runtime
            .begin_text_submission(
                "hello host".to_owned(),
                Vec::new(),
                Vec::new(),
                PromptMode::Queue,
                Vec::new(),
                None,
            )
            .expect("connected runtime accepts a composer submission");

        let result = submit_composer_prompt(&submission)
            .await
            .expect("composer prompt admission succeeds");

        assert!(result.accepted);
        let request = namespace
            .prompt
            .lock()
            .expect("prompt lock poisoned")
            .clone()
            .expect("Session prompt reached the remote namespace");
        assert_eq!(request.request_id, submission.request_id);
        assert_eq!(request.session_id, api::SessionId::new("session-a"));
        assert_eq!(request.mode, PromptMode::Queue);
        assert_eq!(
            request.content,
            vec![api::PromptContentPart::Text {
                text: "hello host".to_owned()
            }]
        );
        assert!(session.snapshot().prompt_attempted);
    }

    #[tokio::test]
    async fn recent_view_retention_survives_main_reference_release() {
        let namespace = Arc::new(RecordingSessionNamespace::default());
        let sessions = ClientSessions::new(api::SessionRemotes {
            session: namespace,
            subagents: Arc::new(UnusedSubagents),
            commands: Arc::new(UnusedCommands),
            event_streams: Arc::new(UnusedEventStreams),
        });
        let session_id = api::SessionId::new("session-a");
        sessions.handle_session_added(api::SessionSummary {
            agent_available: true,
            format_status: None,
            session_id: session_id.clone(),
            updated_at: 1,
            running: false,
            blank: false,
            parent_session_id: None,
            origin: None,
            cwd: Some("/workspace-a".to_owned()),
            projections: None,
        });
        let main = sessions
            .retain(
                SessionTarget::Session(session_id.clone()),
                "mainView",
                vec!["conversation".to_owned()],
                Some(true),
                None,
            )
            .expect("main reference is retained");
        let recent = retain_recent_session_view(&sessions, None, &session_id)
            .expect("nonblank Session receives a recent-view reference");

        main.release();

        let retained = sessions.retain_info(&session_id);
        assert_eq!(retained.reference_count, 1);
        assert_eq!(retained.connection_count, 1);
        assert_eq!(retained.retained_by.get("recentViews"), Some(&1));
        assert!(retained.retained_facets.is_empty());
        drop(recent);
    }

    #[tokio::test]
    async fn recent_view_retention_keeps_replayed_history_available_for_reselection() {
        let disposed = Arc::new(AtomicU64::new(0));
        let sessions = ClientSessions::new(api::SessionRemotes {
            session: Arc::new(RecordingSessionNamespace::default()),
            subagents: Arc::new(UnusedSubagents),
            commands: Arc::new(UnusedCommands),
            event_streams: Arc::new(ReplayEventStreams {
                entry: replay_wire_event(),
                disposed: Arc::clone(&disposed),
            }),
        });
        let session_id = api::SessionId::new("session-a");
        sessions.handle_session_added(api::SessionSummary {
            agent_available: true,
            format_status: None,
            session_id: session_id.clone(),
            updated_at: 1,
            running: false,
            blank: false,
            parent_session_id: None,
            origin: None,
            cwd: Some("/workspace-a".to_owned()),
            projections: None,
        });
        let main = sessions
            .retain(
                SessionTarget::Session(session_id.clone()),
                "mainView",
                vec!["conversation".to_owned()],
                Some(true),
                None,
            )
            .expect("main reference is retained");
        let binding = main.ready().await.expect("history replay opens");
        assert_eq!(binding.event_source.snapshot().entries.len(), 1);
        let recent = retain_recent_session_view(&sessions, None, &session_id)
            .expect("nonblank Session receives a recent-view reference");

        main.release();
        tokio::time::sleep(Duration::from_millis(20)).await;

        assert_eq!(
            binding.event_source.snapshot().entries.len(),
            1,
            "recentViews must preserve the replayed window for reselection"
        );
        assert_eq!(disposed.load(Ordering::SeqCst), 0);

        drop(recent);
        for _ in 0..20 {
            if disposed.load(Ordering::SeqCst) != 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(disposed.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn live_wire_system_message_follows_native_transcript_assembler_path_as_typed_prompt() {
        let wire = api::SessionWireEvent {
            event_type: "system/message".to_owned(),
            seq: 10,
            time: 1000,
            data: json!({
                "turn": 1,
                "step": 1,
                "message": {
                    "role": "system",
                    "content": [
                        {"type":"text","text":" first system "},
                        {"type":"text","text":"second paragraph"}
                    ],
                    "source": {"provider":"nvidia-nim","model":"nemotron"},
                    "id": "system-1"
                }
            }),
            ignorable: None,
            source_event_seqs: None,
            surface_op: Some(json!("append")),
        };
        let entries = vec![api::SessionEventLikeEntry::Event(wire)];
        let mut assembler = BrowserTranscriptAssembler::new();
        assembler.replace(entries.iter().map(runtime_event));
        let snapshot = assembler.snapshot();

        assert!(
            snapshot.rows.iter().any(|row| matches!(
                row,
                BrowserTranscriptRow::Surface(row)
                    if row.kind == "system-prompt" && !row.unknown_append_surface
            )),
            "native runtime wire conversion must type the exact append system/message shape: {:?}",
            snapshot.rows
        );
        assert!(
            !snapshot.rows.iter().any(|row| matches!(
                row,
                BrowserTranscriptRow::Surface(row)
                    if row.kind == "system/message" || row.unknown_append_surface
            )),
            "system/message must never reach the unknown surface fallback: {:?}",
            snapshot.rows
        );
    }
}

#[cfg(test)]
mod conversation_shell_phase_tests {
    use super::*;

    #[test]
    fn completed_session_reselection_is_active_before_replay_rows_arrive() {
        assert_eq!(
            conversation_shell_phase(
                true,
                None,
                None,
                None,
                false,
                None,
                true,
                Some(false),
                false
            ),
            ConversationShellPhase::Active
        );
    }

    #[test]
    fn loading_session_with_unknown_blankness_is_settling_not_hero() {
        assert_eq!(
            conversation_shell_phase(
                true,
                Some(true),
                None,
                None,
                false,
                Some(api::OpenState::Loading),
                false,
                None,
                false,
            ),
            ConversationShellPhase::Settling
        );
        assert_eq!(
            conversation_shell_phase(true, None, None, None, false, None, true, None, false),
            ConversationShellPhase::Settling
        );
    }

    #[test]
    fn genuinely_blank_session_and_absent_session_are_the_only_hero_states() {
        assert_eq!(
            conversation_shell_phase(
                true,
                Some(true),
                None,
                None,
                false,
                Some(api::OpenState::Open),
                false,
                Some(true),
                false,
            ),
            ConversationShellPhase::Hero
        );
        assert_eq!(
            conversation_shell_phase(false, None, None, None, false, None, false, None, false),
            ConversationShellPhase::Hero
        );
    }

    #[test]
    fn restored_rows_prompt_attempt_and_running_state_preclude_hero() {
        for (prompt_attempted, running, rows) in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            assert_eq!(
                conversation_shell_phase(
                    true,
                    Some(true),
                    None,
                    Some(prompt_attempted),
                    running,
                    Some(api::OpenState::Open),
                    false,
                    Some(true),
                    rows,
                ),
                ConversationShellPhase::Active
            );
        }
    }
}

#[cfg(test)]
mod composer_placeholder_tests {
    use super::*;

    #[test]
    fn completed_session_reselection_uses_session_placeholder_before_replay() {
        assert_eq!(
            composer_placeholder_mode(true, None, None, Some(false), false),
            ComposerPlaceholderMode::Session
        );
    }

    #[test]
    fn loading_session_with_unknown_blankness_does_not_use_hero_copy() {
        assert_eq!(
            composer_placeholder_mode(true, Some(true), Some(api::OpenState::Loading), None, false,),
            ComposerPlaceholderMode::Session
        );
    }

    #[test]
    fn restored_rows_keep_session_placeholder_even_if_blank_state_is_stale() {
        assert_eq!(
            composer_placeholder_mode(
                true,
                Some(true),
                Some(api::OpenState::Open),
                Some(true),
                true,
            ),
            ComposerPlaceholderMode::Session
        );
    }

    #[test]
    fn genuinely_blank_new_session_keeps_hero_placeholder() {
        assert_eq!(
            composer_placeholder_mode(
                true,
                Some(true),
                Some(api::OpenState::Open),
                Some(true),
                false,
            ),
            ComposerPlaceholderMode::Hero
        );
        assert_eq!(
            composer_placeholder_mode(false, None, None, None, false),
            ComposerPlaceholderMode::Hero
        );
    }

    #[test]
    fn live_nonblank_session_wins_during_reselection() {
        assert_eq!(
            composer_placeholder_mode(
                true,
                Some(false),
                Some(api::OpenState::Open),
                Some(true),
                false,
            ),
            ComposerPlaceholderMode::Session
        );
    }
}

#[cfg(test)]
mod workspace_picker_selection_tests {
    use super::*;

    #[test]
    fn active_workspace_hint_fills_the_membership_hydration_gap() {
        assert_eq!(
            workspace_picker_selection(None, None, Some("workspace-live")),
            Some("workspace-live".to_owned())
        );
    }

    #[test]
    fn workspace_membership_wins_over_the_creation_hint_once_hydrated() {
        assert_eq!(
            workspace_picker_selection(
                None,
                Some("workspace-hydrated".to_owned()),
                Some("workspace-stale-hint"),
            ),
            Some("workspace-hydrated".to_owned())
        );
    }

    #[test]
    fn pending_user_choice_wins_while_the_pick_is_connecting() {
        assert_eq!(
            workspace_picker_selection(
                Some("workspace-picked"),
                Some("workspace-hydrated".to_owned()),
                Some("workspace-hint"),
            ),
            Some("workspace-picked".to_owned())
        );
    }
}

#[cfg(test)]
mod stop_sequence_configuration_tests {
    use super::*;

    #[test]
    fn stop_interval_reads_the_host_schema_value_or_falls_back_to_default() {
        assert_eq!(stop_sequence_interval_ms(Some(&json!(1250))), 1250);
        assert_eq!(stop_sequence_interval_ms(Some(&json!(1))), 1);
        assert_eq!(
            stop_sequence_interval_ms(Some(&json!(2_147_483_646_u64))),
            2_147_483_646
        );
        assert_eq!(stop_sequence_interval_ms(None), 500);
        assert_eq!(stop_sequence_interval_ms(Some(&json!(0))), 500);
        assert_eq!(
            stop_sequence_interval_ms(Some(&json!(2_147_483_647_u64))),
            500
        );
        assert_eq!(stop_sequence_interval_ms(Some(&json!("1250"))), 500);
    }

    #[test]
    fn startup_keymap_does_not_bind_escape_as_an_action() {
        assert!(
            initial_shell_key_bindings()
                .iter()
                .all(|binding| !format!("{binding:?}").contains("escape")),
            "Escape must reach capture key routing instead of a preempting keymap action"
        );
    }
}

#[cfg(test)]
mod terminal_shell_bounds_tests {
    use super::*;

    fn shell(name: &str, bytes: usize) -> HostTerminalShell {
        HostTerminalShell {
            path: format!("/bin/{name}"),
            args: vec!["x".repeat(bytes)],
            name: name.into(),
        }
    }

    #[test]
    fn shell_discovery_is_count_bounded() {
        let shells = (0..MAX_TERMINAL_SHELLS + 8)
            .map(|index| shell(&index.to_string(), 1))
            .collect();
        assert_eq!(bounded_terminal_shells(shells).len(), MAX_TERMINAL_SHELLS);
    }

    #[test]
    fn shell_discovery_is_byte_bounded_without_splitting_entries() {
        let shells = vec![
            shell("first", 40 * 1024),
            shell("second", 30 * 1024),
            shell("third", 1),
        ];
        let bounded = bounded_terminal_shells(shells);
        assert_eq!(
            bounded
                .iter()
                .map(|shell| shell.name.as_str())
                .collect::<Vec<_>>(),
            ["first", "third"]
        );
        assert!(
            bounded.iter().map(terminal_shell_bytes).sum::<usize>()
                <= MAX_TERMINAL_SHELL_TEXT_BYTES
        );
    }
}
#[cfg(test)]
mod native_command_resolution_tests {
    use super::*;

    fn command(definition_id: Option<&str>, name: &str) -> NativeCommandDescriptor {
        NativeCommandDescriptor {
            definition_id: definition_id.map(str::to_owned),
            name: name.to_owned(),
            description: String::new(),
            input: None,
        }
    }

    #[test]
    fn exact_scoped_command_wins_before_builtin_alias() {
        let commands = vec![
            command(None, "goal"),
            command(Some("@deepseek-ai/dsh-command-goal"), "aim"),
        ];
        assert_eq!(
            resolve_native_command("goal", &commands).map(|command| command.name.as_str()),
            Some("goal")
        );
    }

    #[test]
    fn localized_builtin_alias_resolves_through_definition_id() {
        let commands = vec![command(
            Some("@deepseek-ai/dsh-command-goal"),
            "renamed-goal",
        )];
        for token in ["goal", "目标"] {
            assert_eq!(
                resolve_native_command(token, &commands).map(|command| command.name.as_str()),
                Some("renamed-goal")
            );
        }
    }

    #[test]
    fn matching_display_name_does_not_impersonate_builtin_identity() {
        let commands = vec![command(None, "goal")];
        assert!(resolve_native_command("目标", &commands).is_none());
    }
}

#[cfg(test)]
mod transcript_turn_process_tests {
    use super::*;

    #[test]
    fn completed_turn_status_anchors_at_turn_start_before_process_rows() {
        let rows = completed_turn_rows(
            &[CompletedTurnEvidence {
                turn: 1,
                seq: 42,
                start_seq: Some(7),
                process_seq: Some(7),
                start_time_ms: Some(1_000),
                end_time_ms: 49_000,
                reason: Some(NativeTurnEndReason::Completed),
            }],
            &[],
            Locale::En,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].seq(), 7);
    }
}
