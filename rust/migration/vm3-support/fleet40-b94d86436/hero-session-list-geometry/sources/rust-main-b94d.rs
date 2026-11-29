     1	//! Native GPUI shell for DeepSeek Harness: AppFrame columns, sidebar, conversation and composer.
     2	
     3	mod launch;
     4	mod models_settings;
     5	mod plugin_manager;
     6	mod qr;
     7	mod remote;
     8	mod resilience;
     9	mod settings_integrations;
    10	mod shortcuts;
    11	mod terminal;
    12	mod workspace_files;
    13	
    14	use std::cell::{Cell, RefCell};
    15	use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
    16	use std::rc::Rc;
    17	use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    18	use std::sync::{Arc, mpsc};
    19	use std::time::Duration;
    20	
    21	use async_trait::async_trait;
    22	use dsh_api_session_controller::units::u003::{
    23	    self as api, BeginSubmissionInput, ClientSessions, PromptMode, SessionReference, SessionTarget,
    24	};
    25	use dsh_api_session_controller::units::u010b::select_session_directory;
    26	use dsh_api_terminal_controller::units::u004b::signal::CancelToken as TerminalCancelToken;
    27	use dsh_api_terminal_controller::units::u004b::types::{
    28	    TerminalParty as HostTerminalParty, TerminalProcessState as HostTerminalProcessState,
    29	    TerminalSandboxMode as HostSandboxMode, TerminalShell as HostTerminalShell, WebTerminalInfo,
    30	};
    31	use dsh_api_terminal_controller::units::u004c::client::{ClientTerminals, TerminalOpenTab};
    32	use dsh_api_terminal_controller::units::u004c::model::TerminalView;
    33	use dsh_api_terminal_controller::units::u004c::roster::TerminalRosterWatch;
    34	use dsh_api_workspace_controller::units::u005a::{
    35	    self as workspace_api, ClientWorkspaceModel, WorkspaceListPhase,
    36	};
    37	use dsh_client_central_workflows::{
    38	    CentralConversationEngine, CentralEvent, CentralWorkflowEffects, DefinitionRegistry,
    39	    register_central_definitions,
    40	};
    41	use dsh_client_remote_connection::units::u134a::{PairingDecision, PairingRequestsValue};
    42	use dsh_client_remote_connection::units::u134c::{
    43	    self as remote_connection, ConnectionNoticeModel, RemoteConnectionComposition,
    44	    RemoteConnectionFailure, RemoteConnectionPhase, RemoteOutcome,
    45	};
    46	use dsh_client_shortcuts::units::u144a::{
    47	    ShortcutCommandId, ShortcutContext, ShortcutDispatch, ShortcutRegion, ShortcutSource,
    48	    gesture_from_native_input,
    49	};
    50	use dsh_client_store::units::u139b::ObservableSnapshot;
    51	use dsh_client_ui_account_notifications::units::u140a::{
    52	    self as account_notifications, ABSENT_POLL_INTERVAL_MS, AccountNotificationBatch,
    53	    AccountNotificationEvent, AccountNotificationId, NoticeStack, NoticeSubscription,
    54	    NotificationClient, NotificationLifecycle, NotificationRemote, account_ui_changed,
    55	    account_ui_refreshed, create_notification_client, locale_changed, notice_interaction,
    56	    notification_plugin_disposed,
    57	};
    58	use dsh_client_ui_action_cards::units::u142a::lookup as action_cards_copy;
    59	use dsh_client_ui_agent_preset::units::u154a::{
    60	    AgentPresetCopy, AgentPresetSeatView, AgentPresetSectionView, SeatActions, SectionActions,
    61	    create_plugin_menu_item as agent_preset_create_plugin_menu_item,
    62	    header_label as agent_preset_header_label,
    63	};
    64	use dsh_client_ui_agent_preset::units::u154b::{
    65	    AGENT_PRESET_SETTINGS_NS, AgentPresetApplyOutcome, AgentPresetSeatController,
    66	    AgentPresetSectionController, AgentPresetSettingsController, ConfigFormStatus,
    67	    PresetFormSnapshot, SnapshotStore as AgentPresetSnapshotStore,
    68	    seat_store::{AgentPresetStage, SeatSession, SharedStage},
    69	};
    70	use dsh_client_ui_chat::browser::{
    71	    BrowserEvent, BrowserTranscriptAssembler, BrowserTranscriptRow, BrowserTranscriptSnapshot,
    72	};
    73	use dsh_client_ui_chat::units::u115a::compaction::{
    74	    CompactionCancellation, CompactionEventRecord, CompactionEventsFailure,
    75	    CompactionInteractionState, CompactionPreviewBackend, CompactionSessionAddress,
    76	    SubagentSessionAddress, open_compaction_summary,
    77	};
    78	use dsh_client_ui_chat::units::u115a::format::format_run_duration;
    79	use dsh_client_ui_chat::units::u115a::locale::t as chat_t;
    80	use dsh_client_ui_chat::units::u115a::settings::{
    81	    CollapseTiming, FoldedReplies, LinkOpening, PerformanceUsageMode, TranscriptViewMode,
    82	};
    83	use dsh_client_ui_chat::units::u115a::stats_pills::{
    84	    self as stats_pills, ComposerStatsOpen, SESSION_STATS_KEY, SessionStatsWireProjection,
    85	    StatPillModel, StatsPillDispatch, TOKEN_USAGE_KEY, TokenUsageWireProjection, WindowStats,
    86	    activity_pill_model, apply_stats_pill_gesture, decode_session_stats, decode_token_usage,
    87	    derive_stats_from_browser_rows, derive_stats_from_conversation_nodes, session_stats_projection,
    88	    stats_pills_dock_slot_renderer, token_usage_projection, usage_pill_model,
    89	};
    90	use dsh_client_ui_chat::units::u115a::transcript::{
    91	    CompactionRowBinding, ProcessRowInteraction, Row, SystemPromptInteraction, TurnTailInteraction,
    92	    browser_rows_tail_within, enforce_row_budget, merge_turn_tail_rows,
    93	    render_row_with_interactions, retain_rows_tail_within, scale_turn_tail_rows_for_browser,
    94	};
    95	use dsh_client_ui_chat::units::u116c::framework::{SessionEventLikeRef, SurfaceOp};
    96	use dsh_client_ui_chat::units::u116c::turn_tail::transcript_tail_rows;
    97	use dsh_client_ui_chat::units::u116d::transcript_view_row::{
    98	    TranscriptPreferenceSelection, TranscriptViewRowView,
    99	};
   100	use dsh_client_ui_chat::units::u120a::{
   101	    builtin_composer_dock_entries, fork_at_plan, resolve_composer_dock_entries,
   102	};
   103	use dsh_client_ui_chat::units::u126a::{LIVE_RUN_CLOCK_INTERVAL_MS, render_running_status};
   104	use dsh_client_ui_conversation::units::u117a::assembler::{
   105	    ConversationAssembler, ConversationSnapshot, Event,
   106	};
   107	use dsh_client_ui_conversation::units::u117a::records::{ConversationNode, content_text};
   108	use dsh_client_ui_conversation::units::u117a::{CommandClaim, InputPhase, InputSubmitMode};
   109	use dsh_client_ui_conversation::units::u117b::view_binding::{
   110	    ComposerSubmitGesture, resolve_submit_mode,
   111	};
   112	use dsh_client_ui_conversation::units::u117c::{
   113	    ContextBreakdown, ContextMeterDispatch, ContextMeterGesture, ContextMeterState,
   114	    ContextPressureProjection, HeroGesture, PopoverViewport, render_context_meter,
   115	    render_workspace_chip,
   116	};
   117	use dsh_client_ui_conversation::units::u119c::{
   118	    InputBar, InputBarEvent, InputBarFacts, InputBarProps, InputBarSlot, InputBarVariant,
   119	    derive_input_bar,
   120	};
   121	use dsh_client_ui_conversation::units::u121b::hub::{HubQueuedMessage, decode_inbox_projection};
   122	use dsh_client_ui_conversation::units::u121c::{
   123	    CONTEXT_BREAKDOWN_KEY, CONTEXT_PRESSURE_KEY, decode_context_breakdown, decode_context_pressure,
   124	};
   125	use dsh_client_ui_conversation::units::u125b::EnterBehaviorRow;
   126	use dsh_client_ui_directory_picker_native::units::u134c::LocalDirectoryPicker;
   127	use dsh_client_ui_entry_customization::units::u139c::{
   128	    self as entry_customization, Entry as SidebarMenuEntry, EntryFocusHandles, EntryIconRequest,
   129	    EntryMenuFocusHandles, Region as EntryRegion,
   130	};
   131	use dsh_client_ui_input_trigger::units::u141b::{GuardTier, TriggerGuard, detect_trigger};
   132	use dsh_client_ui_open_in_app::units::u169a::{
   133	    applications::app_label_key,
   134	    locales::message as open_in_app_message,
   135	    open_toast::OpenInAppToastSource,
   136	    outcome::{OpenInAppOutcome, OpenInAppPathFailure},
   137	    view::{
   138	        Execute, OpenTargetApplication, OpenTargetButton, OpenTargetKind, OpenTargetOperation,
   139	        OpenTargetSpec, Report, toast::OpenInAppToast,
   140	    },
   141	};
   142	use dsh_client_ui_permission_presets::units::u147b::copy as permission_copy;
   143	use dsh_client_ui_permission_presets::units::u147b::{
   144	    self as permission_domain, Directory as PermissionDirectory, Mutation as PermissionMutation,
   145	    Picker as PermissionPicker, Preset as PermissionPreset, Surface as PermissionSurface,
   146	};
   147	use dsh_client_ui_plugin_manager::units::u153b::presentation::translate as plugin_copy;
   148	use dsh_client_ui_primitives::units::u131b::controls::{
   149	    StateDotAppearance, StateDotState, state_dot,
   150	};
   151	use dsh_client_ui_primitives::units::u146c::shortcut_keys as render_shortcut_keys;
   152	use dsh_client_ui_reference::units::u147c::{
   153	    CandidateKind as ReferenceCandidateKind, CandidateRow as ReferenceCandidateRow,
   154	    FileCandidateInput, Kind as ReferenceKind, RowIcon as ReferenceRowIcon, SessionCandidateInput,
   155	    Translator as ReferenceTranslator, absolute_mention, crumbs_for, file_candidate,
   156	    format_mention, next_mention, parse_candidate, session_candidate,
   157	};
   158	use dsh_client_ui_schedule::units::u148a::copy::ScheduleCopy;
   159	use dsh_client_ui_schedule::units::u148d::TaskManagerCopy;
   160	use dsh_client_ui_schedule::units::u149a::{StatusFilter, render_task_manager_list};
   161	use dsh_client_ui_settings_account::units::u152b::{
   162	    AccountUi, Balance as AccountBalanceUi, Command as AccountCommand,
   163	    Identity as AccountIdentityUi, Phase as AccountPhaseUi, Profile as AccountProfileUi,
   164	    Query as AccountQuery, SignOutImpact, Wallet as AccountWalletUi,
   165	};
   166	use dsh_client_ui_settings_account::units::u152c::links::{
   167	    ContactConfig, ContactContext, authorize_url_with_theme, contact_url,
   168	};
   169	use dsh_client_ui_settings_account::units::u152c::locales::copy as account_copy;
   170	use dsh_client_ui_settings_general::units::u158a::types::{
   171	    BridgeReply, DesktopChannelBridge, DesktopChannelState, DesktopUpdateBridge,
   172	    DesktopUpdatePhase, DesktopUpdatePresentation, Unsubscribe,
   173	};
   174	use dsh_client_ui_settings_general::units::u158a::{
   175	    self as settings_shell, ConnectionIndicatorState, DesktopUpdateView, SettingsDocumentState,
   176	    SettingsSectionRow, SettingsShellState, SettingsShortcutPresentation,
   177	};
   178	use dsh_client_ui_settings_general::units::u158b::commands::settings_open_shortcut;
   179	use dsh_client_ui_settings_general::units::u158b::views::render_host_release_prompt as render_host_release_change_prompt;
   180	use dsh_client_ui_settings_general::units::u158b::{
   181	    self as desktop_shell, ChannelNoticeOutcome, DesktopChannelFileBridge, DesktopChannelSource,
   182	    DesktopUpdateSource, client_build_version,
   183	};
   184	use dsh_client_ui_settings_general::units::u158b::{
   185	    HostReleaseTracker, WebBootRelease, host_release_from_index_html,
   186	};
   187	use dsh_client_ui_settings_general::units::u158b::{
   188	    SettingsSectionContribution, SettingsSectionFactory, SettingsSectionLabel,
   189	    SettingsSectionRegistration, SettingsSectionRegistry,
   190	};
   191	use dsh_client_ui_settings_general::units::u158b::{
   192	    composition as settings_composition,
   193	    views::{SettingsPanelFocus, render_settings_panel},
   194	};
   195	use dsh_client_ui_settings_models::units::u155b::{
   196	    CredentialOnboardingHost, DeepSeekOnboardingDialog, ModelsCopy, ModelsReply,
   197	    OfficialCredentialTarget, OnboardingComplete,
   198	};
   199	use dsh_client_ui_settings_models::units::u155c::{
   200	    self as models_join, ModelsSettingsStore, ModelsStatus, WELCOME_NOTICE_ACK_FIELD,
   201	    WELCOME_NOTICE_SETTINGS_NAMESPACE, WELCOME_NOTICE_VERSION, WelcomeNotice, WelcomeNoticeStore,
   202	    WelcomeOverlay, WelcomeScopeSnapshot, WelcomeSettingsScope,
   203	};
   204	use dsh_client_ui_settings_session_log::units::u152c::locales::copy as session_log_copy;
   205	use dsh_client_ui_shortcuts::units::u142c::{
   206	    self as shortcut_ui, ReferenceView, Write as ShortcutWrite, gpui_key_identity,
   207	};
   208	use dsh_client_ui_sidebar::units::u168a::{
   209	    self as sidebar_shell, SidebarAction, SidebarPanelMetadata, SidebarState,
   210	};
   211	use dsh_client_ui_sidebar::units::u168b::official_entry;
   212	use dsh_client_ui_sidebar_browser::units::u169b::{
   213	    BrowserController, BrowserState, BrowserTabView, SharedBrowserStore,
   214	};
   215	use dsh_client_ui_sidebar_documentpreview::units::u164a::{
   216	    face::document_content,
   217	    model::ExcelLimits,
   218	    registry::{
   219	        DocumentLoadMode, DocumentPreviewDefinition, builtin_document_previews,
   220	        matching_document_previews,
   221	    },
   222	    store::{DocumentFileBytes, RemoteFailure, TextPage, TextTabState},
   223	    view::{
   224	        DocumentData, DocumentPreview, DocumentPreviewEvent, DocumentPreviewSnapshot,
   225	        derive_document_data,
   226	    },
   227	    zoom::ZoomPreference,
   228	};
   229	use dsh_client_ui_sidebar_files::units::u162a::{
   230	    EntryKind as FileEntryKind, FilesController, FilesNavigatorEvent, FilesNavigatorView,
   231	    WorkspaceEntry, files_copy,
   232	};
   233	use dsh_client_ui_sidebar_files::units::u162c::default_search_preferences;
   234	use dsh_client_ui_sidebar_right::units::u161a::{
   235	    SidebarPaneKind, SidebarPaneState, SidebarRightController, SidebarRightLayout,
   236	    SidebarRightView, SidebarTabState, clamp_floating_position, clamp_split_ratio, close_tab,
   237	    occurrence_key, open_tab, sidebar_copy,
   238	};
   239	use dsh_client_ui_sidebar_terminal::units::u168c::{
   240	    TerminalPhase, TerminalProcessState, TerminalStatus, fit_grid, rename_commit,
   241	    status_locale_key, terminal_copy, terminal_cursor_colors, terminal_row_styled_text,
   242	    terminal_row_window, terminal_status, terminal_visible_rows,
   243	};
   244	use dsh_client_ui_skill::units::u154c::locales::{SkillKey, message as skill_message};
   245	use dsh_client_ui_skill::units::u154c::row::{
   246	    ResultBlock as SkillResultBlock, SkillCall, SkillRow, ToolError as SkillToolError,
   247	};
   248	use dsh_client_ui_theme::units::u138a::{FontRole, ThemeRuntime, ThemeSettings, ThemeSnapshot};
   249	use dsh_client_ui_theme::units::u138b::{
   250	    AppearanceRow as ThemeAppearanceRow, FontSettingsGroup,
   251	    shortcuts::{Gesture as FontSizeGesture, match_font_size_gesture},
   252	};
   253	use dsh_client_ui_workflow_run::units::u156c::{SessionId, SubagentAddress, WorkflowRunPanel};
   254	use dsh_client_ui_workspace::units::u163a::locales::workspace_copy;
   255	use dsh_client_ui_workspace::units::u163a::model as ui_workspace_model;
   256	use dsh_client_ui_workspace::units::u163a::stores::{
   257	    SessionGroupBy, WorkspaceViewStore, pin_order_accounts, pin_order_source,
   258	};
   259	use dsh_client_ui_workspace::units::u163a::tree::{ArchivedFilter, SessionOrderBy};
   260	use dsh_client_ui_workspace::units::u163a::{
   261	    WorkspaceChoice, WorkspacePicker, WorkspacePickerEvent,
   262	};
   263	use dsh_client_ui_workspace::units::u163b::contract::{
   264	    RowToast, SessionArchiveConfirmRequest, SessionRenameTarget, ToastActionId,
   265	    WorkspaceActionKind, WorkspaceActionRequest,
   266	};
   267	use dsh_client_ui_workspace::units::u163b::{WorkspaceDialogEvent, WorkspaceDialogsView};
   268	use dsh_client_ui_workspace::units::u163c::{
   269	    ArchiveConfirmEvent, SessionArchiveConfirmView, SessionRenameEvent, SessionRenameView,
   270	    WorkspaceToastEvent, WorkspaceToastView,
   271	};
   272	use dsh_client_ui_workspace::units::u165c::ordering::{
   273	    OrderingInputs, active_session_orders, ordered_flat_sessions, ordered_ungrouped_sessions,
   274	    ordered_workspace_sessions, ungrouped_member_ids,
   275	};
   276	use dsh_client_ui_workspace::units::u165c::{
   277	    BrowserSnapshot, WorkspaceBrowser, WorkspaceBrowserEvent,
   278	};
   279	use dsh_client_web::units::u143c::{BrowserActivationReport, activate_static_settings_manifest};
   280	use dsh_host::supervisor::{BackendController, ProcessBackend};
   281	use dsh_prelude::anyhow;
   282	use dsh_ui_prelude::components::{
   283	    icon_button, list_scroll_area, scroll_area, switch_visual, truncated,
   284	};
   285	use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
   286	use dsh_ui_prelude::gpui::{
   287	    self, AnyElement, App, Application, ClipboardItem, Context, CursorStyle, Div, Entity,
   288	    ExternalPaths, FocusHandle, Focusable, FontWeight, KeyBinding, KeyDownEvent, KeyUpEvent,
   289	    ListAlignment, ListState, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
   290	    ScrollHandle, SharedString, Styled, Subscription, Task, Timer, Window, actions, anchored,
   291	    deferred, div, linear_color_stop, linear_gradient, point, prelude::*, px, relative,
   292	};
   293	use dsh_ui_prelude::layout::{self, SidebarPresentation};
   294	use dsh_ui_prelude::locale::ns;
   295	use dsh_ui_prelude::metrics::{composer as cm, conversation as conv, radius, sidebar as sb};
   296	use dsh_ui_prelude::theme::appearance_from_window;
   297	use dsh_ui_prelude::window::{
   298	    leading_chrome_clearance, main_window_options, windows_caption_controls,
   299	};
   300	use dsh_ui_prelude::{
   301	    ActiveTheme, Appearance, Catalog, DshAssets, Elevation, FishLogo, FocusRing, InputModality,
   302	    Locale, Localize, Platform, Theme, WindowDragRegion, icon,
   303	};
   304	use futures::future::{FutureExt, LocalBoxFuture};
   305	use futures::{SinkExt, StreamExt};
   306	use models_settings::NativeModelsSection;
   307	use resilience::ResidencyLimits;
   308	use serde_json::{Value, json};
   309	use settings_integrations::{
   310	    ClipboardWriteReceiver, ClipboardWriteSender, NativeAgentPresetsRemote, NativeClipboardWriter,
   311	    NativeModelsHost, NativeRemoteConnectionRemote, NativeSettingsSchema,
   312	    NativeSettingsUpdateRemote, remote_connection_call_raw, remote_connection_method_missing,
   313	};
   314	use terminal::TerminalPresentation;
   315	use workspace_files::{
   316	    BINARY_PREVIEW_BYTES, FileOperationKind, WorkspaceBackend, available_open_apps,
   317	    open_target_path,
   318	};
   319	
   320	const MAX_RESIDENT_TURN_TAILS: usize = 256;
   321	
   322	actions!(
   323	    dsh,
   324	    [
   325	        ToggleSidebar,
   326	        ToggleFiles,
   327	        NewSession,
   328	        SendMessage,
   329	        FocusNext,
   330	        FocusPrevious,
   331	        CloseDrawer,
   332	        ToggleTerminal,
   333	        NewTerminal,
   334	        OpenSettings,
   335	        Quit
   336	    ]
   337	);
   338	
   339	/// Empty detection trims like the oracle input machine, but the admitted draft
   340	/// remains the exact editor snapshot including edge whitespace.
   341	fn composer_submission_body(draft: &str) -> Option<String> {
   342	    (!draft.trim().is_empty()).then(|| draft.to_owned())
   343	}
   344	
   345	/// Read the busy-Enter preference the conversation settings expose under the
   346	/// canonical `ui-conversation` namespace. Queue stays the default because it is
   347	/// the only safe mode outside a steer-capable running Session.
   348	fn busy_enter_preference(value: Option<&Value>) -> InputSubmitMode {
   349	    match value.and_then(Value::as_str) {
   350	        Some("steer") => InputSubmitMode::Steer,
   351	        _ => InputSubmitMode::Queue,
   352	    }
   353	}
   354	
   355	/// One-shot, external, and unknown subagents cannot accept steered input, so
   356	/// they degrade every busy gesture to followup/queue admission.
   357	fn composer_steering_available(subagent: Option<&api::SubagentAddress>) -> bool {
   358	    match subagent {
   359	        None => true,
   360	        Some(address) => address.mode == api::SubagentMode::Continuable,
   361	    }
   362	}
   363	
   364	fn composer_prompt_mode(mode: InputSubmitMode) -> PromptMode {
   365	    match mode {
   366	        InputSubmitMode::Queue => PromptMode::Queue,
   367	        InputSubmitMode::Steer => PromptMode::Steer,
   368	    }
   369	}
   370	
   371	/// Admission of one composer prompt past the Host round-trip. The completion
   372	/// keeps running on the runtime after acceptance so dropping the race never
   373	/// cancels the in-flight prompt.
   374	enum ComposerAdmission {
   375	    Accepted,
   376	    Completed(api::RemoteResult<api::SessionPromptValue>),
   377	    AcceptChannelClosed,
   378	    TransportDropped,
   379	}
   380	
   381	/// Owns one installed main-session generation. Dropping the owner cancels the
   382	/// foreground task before releasing the session reference, so a replaced poller
   383	/// cannot outlive its reference or publish into a newer selection.
   384	struct SessionRuntimeOwner {
   385	    generation: u64,
   386	    reference: Arc<SessionReference>,
   387	    task: Option<gpui::Task<()>>,
   388	}
   389	
   390	impl SessionRuntimeOwner {
   391	    fn new(generation: u64, reference: Arc<SessionReference>) -> Self {
   392	        Self {
   393	            generation,
   394	            reference,
   395	            task: None,
   396	        }
   397	    }
   398	}
   399	
   400	impl Drop for SessionRuntimeOwner {
   401	    fn drop(&mut self) {
   402	        if let Some(task) = self.task.take() {
   403	            drop(task);
   404	        }
   405	        self.reference.release();
   406	    }
   407	}
   408	
   409	/// A `recentViews` reference releases itself when the shell evicts or replaces it.
   410	/// Keeping this as a wrapper makes every removal path release exactly once.
   411	struct RetainedRecentSession(SessionReference);
   412	
   413	impl Drop for RetainedRecentSession {
   414	    fn drop(&mut self) {
   415	        self.0.release();
   416	    }
   417	}
   418	
   419	/// Composer projections retained in typed scalar form. Copying only these
   420	/// fixed-size wire views keeps projection residency independent of the rest of
   421	/// the Session projection store (inbox, catalogs, and other variable-size keys).
   422	#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
   423	struct ComposerProjectionValues {
   424	    session_stats: Option<SessionStatsWireProjection>,
   425	    token_usage: Option<TokenUsageWireProjection>,
   426	    context_pressure: Option<ContextPressureProjection>,
   427	    context_breakdown: Option<ContextBreakdown>,
   428	}
   429	
   430	fn composer_projection_values(session: &api::Session) -> ComposerProjectionValues {
   431	    let projections = &session.projections;
   432	    ComposerProjectionValues {
   433	        session_stats: projections
   434	            .get(SESSION_STATS_KEY)
   435	            .and_then(|value| decode_session_stats(&value)),
   436	        token_usage: projections
   437	            .get(TOKEN_USAGE_KEY)
   438	            .and_then(|value| decode_token_usage(&value)),
   439	        context_pressure: projections
   440	            .get(CONTEXT_PRESSURE_KEY)
   441	            .and_then(|value| decode_context_pressure(&value)),
   442	        context_breakdown: projections
   443	            .get(CONTEXT_BREAKDOWN_KEY)
   444	            .and_then(|value| decode_context_breakdown(&value)),
   445	    }
   446	}
   447	
   448	#[derive(Clone, Debug, PartialEq, Eq)]
   449	struct WorkspaceSessionHint {
   450	    session_id: api::SessionId,
   451	    workspace_id: String,
   452	    path: String,
   453	}
   454	
   455	/// Composer placeholder posture. `Hero` is only the new/blank-session home
   456	/// posture; any evidence that the active conversation already exists uses the
   457	/// ordinary session prompt even if transcript replay is still catching up.
   458	#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
   459	enum ComposerPlaceholderMode {
   460	    #[default]
   461	    Hero,
   462	    Session,
   463	}
   464	
   465	/// Oracle Conversation shell phase. `Hero` is the only state that may show
   466	/// home copy; `Settling` keeps the existing-session composer mounted but
   467	/// invisible while history replay makes blankness unknowable.
   468	#[derive(Clone, Copy, Debug, PartialEq, Eq)]
   469	enum ConversationShellPhase {
   470	    Hero,
   471	    Settling,
   472	    Active,
   473	}
   474	
   475	/// Port of `conversationPhase` plus the hero/settling decision in the
   476	/// TypeScript `ConversationMainPanel`. Catalog blank evidence stands in for
   477	/// the blank state the oracle's lazily materialized Session object already
   478	/// carries before its open round-trip settles.
   479	#[allow(clippy::too_many_arguments)]
   480	fn conversation_shell_phase(
   481	    session_present: bool,
   482	    live_session_blank: Option<bool>,
   483	    live_awaiting_first_turn: Option<bool>,
   484	    live_prompt_attempted: Option<bool>,
   485	    live_running: bool,
   486	    live_open_state: Option<api::OpenState>,
   487	    binding_pending: bool,
   488	    selected_session_blank: Option<bool>,
   489	    conversation_active: bool,
   490	) -> ConversationShellPhase {
   491	    if !session_present {
   492	        return ConversationShellPhase::Hero;
   493	    }
   494	    let blank = live_session_blank.or(selected_session_blank);
   495	    let nonblank_active = blank == Some(false) && live_awaiting_first_turn != Some(true);
   496	    let active = conversation_active || live_running || nonblank_active;
   497	    let shell_blank = !active && live_prompt_attempted != Some(true);
   498	    if !shell_blank {
   499	        return ConversationShellPhase::Active;
   500	    }
   501	    // A reference starts opening as soon as it is retained. Before the native
   502	    // binding is installed there is no live open state, which is the same
   503	    // replay-settling window rather than evidence of a blank home session.
   504	    let loading = binding_pending || live_open_state == Some(api::OpenState::Loading);
   505	    if loading && selected_session_blank != Some(true) {
   506	        return ConversationShellPhase::Settling;
   507	    }
   508	    if live_open_state == Some(api::OpenState::Open) || selected_session_blank == Some(true) {
   509	        ConversationShellPhase::Hero
   510	    } else {
   511	        ConversationShellPhase::Active
   512	    }
   513	}
   514	
   515	fn composer_placeholder_mode(
   516	    session_present: bool,
   517	    live_session_blank: Option<bool>,
   518	    live_open_state: Option<api::OpenState>,
   519	    selected_session_blank: Option<bool>,
   520	    transcript_has_rows: bool,
   521	) -> ComposerPlaceholderMode {
   522	    if transcript_has_rows
   523	        || live_session_blank == Some(false)
   524	        || selected_session_blank == Some(false)
   525	    {
   526	        return ComposerPlaceholderMode::Session;
   527	    }
   528	    if !session_present
   529	        || selected_session_blank == Some(true)
   530	        || (live_session_blank == Some(true) && live_open_state == Some(api::OpenState::Open))
   531	    {
   532	        ComposerPlaceholderMode::Hero
   533	    } else {
   534	        // An existing Session whose blankness is still unknown is settling,
   535	        // not a hero. The oracle keeps hero copy out of that loading state.
   536	        ComposerPlaceholderMode::Session
   537	    }
   538	}
   539	
   540	#[derive(Clone, Copy, Debug, PartialEq, Eq)]
   541	enum NativeTurnEndReason {
   542	    Aborted,
   543	    Interrupted,
   544	    Error,
   545	    MaxTokens,
   546	    Completed,
   547	}
   548	
   549	#[derive(Clone, Copy, Debug, PartialEq, Eq)]
   550	struct CompletedTurnEvidence {
   551	    turn: u64,
   552	    seq: u64,
   553	    start_seq: Option<u64>,
   554	    process_seq: Option<u64>,
   555	    start_time_ms: Option<i64>,
   556	    end_time_ms: i64,
   557	    reason: Option<NativeTurnEndReason>,
   558	}
   559	
   560	fn native_turn_end_reason(data: &Value) -> Option<NativeTurnEndReason> {
   561	    match data
   562	        .get("reason")
   563	        .and_then(|reason| reason.get("kind"))
   564	        .and_then(Value::as_str)
   565	    {
   566	        Some("aborted") => Some(NativeTurnEndReason::Aborted),
   567	        Some("interrupted") => Some(NativeTurnEndReason::Interrupted),
   568	        Some("error") => Some(NativeTurnEndReason::Error),
   569	        Some("max-tokens" | "maxTokens") => Some(NativeTurnEndReason::MaxTokens),
   570	        Some("completed") => Some(NativeTurnEndReason::Completed),
   571	        _ => None,
   572	    }
   573	}
   574	
   575	fn completed_turn_evidence(entries: &[api::SessionEventLikeEntry]) -> Vec<CompletedTurnEvidence> {
   576	    use std::collections::BTreeMap;
   577	
   578	    #[derive(Default)]
   579	    struct OpenTurn {
   580	        start_seq: Option<u64>,
   581	        process_seq: Option<u64>,
   582	        start_time_ms: Option<i64>,
   583	        end: Option<CompletedTurnEvidence>,
   584	    }
   585	
   586	    let mut order = Vec::new();
   587	    let mut turns: BTreeMap<u64, OpenTurn> = BTreeMap::new();
   588	    for entry in entries {
   589	        let api::SessionEventLikeEntry::Event(event) = entry else {
   590	            continue;
   591	        };
   592	        let Some(turn) = event.data.get("turn").and_then(Value::as_u64) else {
   593	            continue;
   594	        };
   595	        let evidence = turns.entry(turn).or_insert_with(|| {
   596	            order.push(turn);
   597	            OpenTurn::default()
   598	        });
   599	        match event.event_type.as_str() {
   600	            "turn/start" if evidence.start_time_ms.is_none() => {
   601	                evidence.start_seq = Some(event.seq.max(0) as u64);
   602	                evidence.start_time_ms = Some(event.time);
   603	            }
   604	            "assistant/message" | "assistant/attempt" | "tool/call" | "tool/result"
   605	            | "llm/retry"
   606	                if evidence.process_seq.is_none() =>
   607	            {
   608	                evidence.process_seq = Some(event.seq.max(0) as u64);
   609	            }
   610	            "turn/end" if evidence.end.is_none() => {
   611	                evidence.end = Some(CompletedTurnEvidence {
   612	                    turn,
   613	                    seq: event.seq.max(0) as u64,
   614	                    start_seq: evidence.start_seq,
   615	                    process_seq: evidence.process_seq,
   616	                    start_time_ms: evidence.start_time_ms,
   617	                    end_time_ms: event.time,
   618	                    reason: native_turn_end_reason(&event.data),
   619	                });
   620	            }
   621	            _ => {}
   622	        }
   623	    }
   624	    order
   625	        .into_iter()
   626	        .filter_map(|turn| turns.get(&turn).and_then(|evidence| evidence.end))
   627	        .collect()
   628	}
   629	
   630	fn project_turn_tail_rows(entries: &[api::SessionEventLikeEntry]) -> Vec<Row> {
   631	    let events: Vec<SessionEventLikeRef<'_>> = entries
   632	        .iter()
   633	        .filter_map(|entry| {
   634	            let event = entry.as_event()?;
   635	            Some(SessionEventLikeRef {
   636	                event_type: &event.event_type,
   637	                seq: event.seq.max(0) as u64,
   638	                time: event.time.max(0) as u64,
   639	                data: &event.data,
   640	                surface_op: event
   641	                    .surface_op
   642	                    .as_ref()
   643	                    .and_then(|op| serde_json::from_value::<SurfaceOp>(op.clone()).ok()),
   644	            })
   645	        })
   646	        .collect();
   647	    let mut rows = scale_turn_tail_rows_for_browser(transcript_tail_rows(&events));
   648	    let limits = ResidencyLimits::default();
   649	    for row in &mut rows {
   650	        enforce_row_budget(row, limits.max_item_bytes);
   651	    }
   652	    retain_rows_tail_within(&mut rows, MAX_RESIDENT_TURN_TAILS, limits.max_bytes);
   653	    rows
   654	}
   655	
   656	fn skill_error_from_metadata(metadata: Option<&str>) -> Option<SkillToolError> {
   657	    let value = serde_json::from_str::<Value>(metadata?).ok()?;
   658	    let error = value.get("error")?.as_object()?;
   659	    Some(SkillToolError {
   660	        name: error.get("name")?.as_str()?.to_owned(),
   661	        code: error.get("code")?.as_str()?.to_owned(),
   662	    })
   663	}
   664	
   665	/// Rebuild the exact keyed skill payload retained by the flat transcript row.
   666	fn skill_call_from_tool_row(row: &Row) -> Option<SkillCall> {
   667	    let Row::Tool {
   668	        call_id,
   669	        name,
   670	        phase,
   671	        args_raw,
   672	        result_content,
   673	        is_error,
   674	        metadata,
   675	        ..
   676	    } = row
   677	    else {
   678	        return None;
   679	    };
   680	    if name != "skill" {
   681	        return None;
   682	    }
   683	    let args_raw = (!args_raw.is_empty()).then(|| args_raw.clone());
   684	    match phase.as_str() {
   685	        "preparing" => Some(SkillCall::Preparing),
   686	        "result" => {
   687	            let content = result_content
   688	                .iter()
   689	                .map(|part| {
   690	                    if part.get("type").and_then(Value::as_str) == Some("text") {
   691	                        if let Some(text) = part.get("text").and_then(Value::as_str) {
   692	                            return SkillResultBlock::Text(text.to_owned());
   693	                        }
   694	                    }
   695	                    SkillResultBlock::StructuredJson(
   696	                        serde_json::to_string_pretty(part).unwrap_or_else(|_| "null".into()),
   697	                    )
   698	                })
   699	                .collect();
   700	            Some(SkillCall::Settled {
   701	                call_id: call_id.clone(),
   702	                args_raw,
   703	                is_error: *is_error,
   704	                error: skill_error_from_metadata(metadata.as_deref()),
   705	                content,
   706	            })
   707	        }
   708	        _ => Some(SkillCall::Started {
   709	            call_id: call_id.clone(),
   710	            args_raw,
   711	        }),
   712	    }
   713	}
   714	
   715	fn completed_turn_rows(
   716	    turns: &[CompletedTurnEvidence],
   717	    facts: &[dsh_client_ui_chat::browser::BrowserTurnFacts],
   718	    locale: Locale,
   719	) -> Vec<Row> {
   720	    turns
   721	        .iter()
   722	        .filter_map(|turn| {
   723	            let stopped = matches!(
   724	                turn.reason,
   725	                Some(NativeTurnEndReason::Aborted | NativeTurnEndReason::Interrupted)
   726	            );
   727	            let elapsed = turn
   728	                .start_time_ms
   729	                .map(|start| (turn.end_time_ms - start).max(1000));
   730	            let duration = match (elapsed, stopped, turn.reason) {
   731	                (Some(ms), false, reason) if reason != Some(NativeTurnEndReason::Error) => {
   732	                    format_run_duration(ms, locale)
   733	                }
   734	                _ => Vec::new(),
   735	            };
   736	            let label = if stopped {
   737	                chat_t(locale, "message.stopped")
   738	            } else if turn.reason == Some(NativeTurnEndReason::Error) {
   739	                chat_t(locale, "message.turnProcess.failed")
   740	            } else if duration.is_empty() {
   741	                chat_t(locale, "message.turnProcess.worked")
   742	            } else {
   743	                chat_t(locale, "message.turnProcess.took")
   744	            };
   745	            let facts = facts.iter().find(|facts| facts.turn as u64 == turn.turn);
   746	            Some(Row::TurnStatus {
   747	                seq: turn.process_seq.or(turn.start_seq).unwrap_or(turn.seq),
   748	                label,
   749	                duration,
   750	                message_count: facts.map(|facts| facts.message_count),
   751	                tool_call_count: facts.map(|facts| facts.tool_call_count),
   752	                subagent_count: facts.map(|facts| facts.subagent_count),
   753	            })
   754	        })
   755	        .collect()
   756	}
   757	
   758	#[derive(Clone, Debug, serde::Deserialize)]
   759	struct NativeCommandInputDescriptor {
   760	    hint: String,
   761	    #[serde(default)]
   762	    attachments: bool,
   763	}
   764	
   765	#[derive(Clone, Debug, serde::Deserialize)]
   766	struct NativeCommandDescriptor {
   767	    name: String,
   768	    description: String,
   769	    input: Option<NativeCommandInputDescriptor>,
   770	}
   771	
   772	#[derive(Clone, Debug, serde::Deserialize)]
   773	#[serde(rename_all = "camelCase")]
   774	struct NativeSkillEntry {
   775	    name: String,
   776	    description: String,
   777	    model_invocable: bool,
   778	}
   779	
   780	#[derive(Clone, Debug, serde::Deserialize)]
   781	struct NativeSkillCatalog {
   782	    skills: Vec<NativeSkillEntry>,
   783	}
   784	
   785	#[derive(Clone, Debug, serde::Deserialize)]
   786	struct NativeFileReferenceCandidate {
   787	    path: String,
   788	    kind: ReferenceCandidateKind,
   789	}
   790	
   791	#[derive(Clone, Debug, serde::Deserialize)]
   792	#[serde(rename_all = "camelCase")]
   793	struct NativeSessionReferenceCandidate {
   794	    session_id: String,
   795	    label: String,
   796	    display_title: Option<String>,
   797	    cwd: Option<String>,
   798	    same_workspace: bool,
   799	    created_at: i64,
   800	    mention: String,
   801	}
   802	
   803	/// Live `@` completion generation owned by the shell. Rows are the exact
   804	/// ui-reference projection; endpoint absence/ failure publishes an empty ready
   805	/// generation rather than manufacturing browser-side workspace scans.
   806	#[derive(Clone, Debug)]
   807	struct NativeReferenceMenu {
   808	    hit: dsh_client_ui_input_trigger::units::u141b::TriggerHit,
   809	    generation: u64,
   810	    loading: bool,
   811	    drilled: bool,
   812	    rows: Vec<ReferenceCandidateRow>,
   813	}
   814	
   815	#[derive(Default)]
   816	struct ChatRuntime {
   817	    assembler: BrowserTranscriptAssembler,
   818	    /// Latest central-event window awaiting one observer-time engine replacement.
   819	    /// Superseded windows are dropped unread instead of retaining every raw event.
   820	    pending_central_events: Option<Vec<CentralEvent>>,
   821	    composer_projections: ComposerProjectionValues,
   822	    /// Scalar completed-turn evidence refolded with the transcript window.
   823	    /// Payloads are dropped after assembly; each row keeps only ordering,
   824	    /// timestamps, and terminal reason needed for exact elapsed copy.
   825	    turn_statuses: Vec<CompletedTurnEvidence>,
   826	    /// Completed-turn footer rows projected while the owned event window is
   827	    /// in hand, then bounded and retained without duplicating the raw events.
   828	    turn_tail_rows: Vec<Row>,
   829	    session: Option<std::sync::Arc<api::Session>>,
   830	    sessions: Option<std::sync::Arc<ClientSessions>>,
   831	    session_client: Option<remote::HostUnaryClient>,
   832	    host_runtime: Option<tokio::runtime::Handle>,
   833	    workspaces: Option<Arc<ClientWorkspaceModel>>,
   834	    workspace_follow: Option<remote::NativeWorkspaceFollowControl>,
   835	    session_control: Option<remote::NativeSessionControl>,
   836	    workspace_subscription: Option<workspace_api::WorkspaceSubscription>,
   837	    active_session_id: Option<api::SessionId>,
   838	    /// Catalog/creation evidence for whether the selected Session is blank.
   839	    /// Live Session state takes precedence once installed; this bridges the
   840	    /// selection before its binding finishes opening.
   841	    active_session_blank: Option<bool>,
   842	    /// The latest nonblank Session left by the main view. Retaining it before
   843	    /// the old main reference drops closes the zero-reference reopen race;
   844	    /// keeping only the latest left Session bounds native resident history.
   845	    recent_session_view: Option<(api::SessionId, RetainedRecentSession)>,
   846	    running_turn_start_ms: Option<i64>,
   847	    session_runtime: Option<SessionRuntimeOwner>,
   848	    session_generation: u64,
   849	    active_workspace_hint: Option<WorkspaceSessionHint>,
   850	    reference: Option<SessionReference>,
   851	    terminals: Option<Arc<ClientTerminals>>,
   852	    session_list_subscription: Option<Box<dyn Fn() + Send + Sync + 'static>>,
   853	    error: Option<String>,
   854	    backend_state: Option<launch::BackendState>,
   855	    backend_revision: u64,
   856	    revision: u64,
   857	}
   858	
   859	fn runtime_event(entry: &api::SessionEventLikeEntry) -> BrowserEvent {
   860	    match entry {
   861	        api::SessionEventLikeEntry::Event(event) => BrowserEvent {
   862	            kind: event.event_type.clone(),
   863	            seq: event.seq.max(0) as f64,
   864	            time: event.time as f64,
   865	            data: event.data.clone(),
   866	            surface_op: event.surface_op.clone(),
   867	            transient: false,
   868	        },
   869	        api::SessionEventLikeEntry::Transient(event) => BrowserEvent {
   870	            kind: event.event_type.clone(),
   871	            seq: event.seq.max(0.0),
   872	            time: event.time as f64,
   873	            data: serde_json::json!({
   874	                "attemptId": event.data.attempt_id,
   875	                "turn": event.data.turn,
   876	                "step": event.data.step,
   877	                "chunk": event.data.chunk,
   878	            }),
   879	            surface_op: None,
   880	            transient: true,
   881	        },
   882	    }
   883	}
   884	
   885	fn runtime_central_event(entry: &api::SessionEventLikeEntry) -> CentralEvent {
   886	    let event = runtime_event(entry);
   887	    CentralEvent {
   888	        type_name: event.kind,
   889	        seq: event.seq.max(0.0) as u64,
   890	        time: event.time as i64,
   891	        data: event.data,
   892	        transient: matches!(entry, api::SessionEventLikeEntry::Transient(_)),
   893	        surface_op: match entry {
   894	            api::SessionEventLikeEntry::Event(event) => event
   895	                .surface_op
   896	                .as_ref()
   897	                .and_then(Value::as_str)
   898	                .map(str::to_owned),
   899	            api::SessionEventLikeEntry::Transient(_) => None,
   900	        },
   901	    }
   902	}
   903	
   904	fn running_turn_start_ms(entries: &[api::SessionEventLikeEntry]) -> Option<i64> {
   905	    let mut open: Vec<(u64, i64)> = Vec::new();
   906	    for entry in entries {
   907	        let api::SessionEventLikeEntry::Event(event) = entry else {
   908	            continue;
   909	        };
   910	        let Some(turn) = event.data.get("turn").and_then(Value::as_u64) else {
   911	            continue;
   912	        };
   913	        match event.event_type.as_str() {
   914	            "turn/start" => {
   915	                if !open.iter().any(|(candidate, _)| *candidate == turn) {
   916	                    open.push((turn, event.time));
   917	                }
   918	            }
   919	            "turn/end" => open.retain(|(candidate, _)| *candidate != turn),
   920	            _ => {}
   921	        }
   922	    }
   923	    open.last().map(|(_, time)| *time)
   924	}
   925	
   926	impl ChatRuntime {
   927	    fn owns_session_generation(&self, generation: u64) -> bool {
   928	        self.session_runtime
   929	            .as_ref()
   930	            .is_some_and(|owner| owner.generation == generation)
   931	    }
   932	
   933	    fn snapshot(&self) -> BrowserTranscriptSnapshot {
   934	        self.assembler.snapshot()
   935	    }
   936	
   937	    /// Replace the contiguous window while retaining no duplicate raw event
   938	    /// vector. Browser rows own transcript state; central workflow events are
   939	    /// held only until the shell consumes them once.
   940	    fn replace_window(
   941	        &mut self,
   942	        entries: Vec<api::SessionEventLikeEntry>,
   943	        composer_projections: ComposerProjectionValues,
   944	    ) {
   945	        self.running_turn_start_ms = running_turn_start_ms(&entries);
   946	        self.turn_statuses = completed_turn_evidence(&entries);
   947	        self.turn_tail_rows = project_turn_tail_rows(&entries);
   948	        let central_events = entries.iter().map(runtime_central_event).collect();
   949	        self.assembler.replace(entries.iter().map(runtime_event));
   950	        self.pending_central_events = Some(central_events);
   951	        self.composer_projections = composer_projections;
   952	        self.revision = self.revision.saturating_add(1);
   953	    }
   954	
   955	    fn take_central_events(&mut self) -> Option<Vec<CentralEvent>> {
   956	        self.pending_central_events.take()
   957	    }
   958	
   959	    fn begin_text_submission(
   960	        &mut self,
   961	        text: String,
   962	        mode: PromptMode,
   963	        on_accept: Option<api::session::AcceptCallback>,
   964	    ) -> Option<ComposerPromptSubmission> {
   965	        let Some(session) = self.session.clone() else {
   966	            self.error = Some("Host session is not connected".into());
   967	            return None;
   968	        };
   969	        let submission = session.begin_submission(BeginSubmissionInput {
   970	            mode,
   971	            text: text.clone(),
   972	            attachments: Vec::new(),
   973	            on_accept,
   974	            on_retire: None,
   975	        });
   976	        Some(ComposerPromptSubmission {
   977	            session,
   978	            request_id: submission.request_id,
   979	            generation: self.session_generation,
   980	            mode,
   981	            text,
   982	        })
   983	    }
   984	}
   985	
   986	/// Identity and content for one composer prompt whose local echo has been
   987	/// registered but whose Host admission round-trip has not completed yet.
   988	struct ComposerPromptSubmission {
   989	    session: Arc<api::Session>,
   990	    request_id: api::SessionRequestId,
   991	    generation: u64,
   992	    mode: PromptMode,
   993	    text: String,
   994	}
   995	
   996	/// Admit one registered composer echo through the same Session object operation
   997	/// as the browser oracle: local echo first, Host prompt round-trip second.
   998	async fn submit_composer_prompt(
   999	    submission: &ComposerPromptSubmission,
  1000	) -> api::RemoteResult<api::SessionPromptValue> {
  1001	    submission
  1002	        .session
  1003	        .prompt(
  1004	            vec![api::PromptContentPart::Text {
  1005	                text: submission.text.clone(),
  1006	            }],
  1007	            submission.mode,
  1008	            None,
  1009	            Some(submission.request_id.clone()),
  1010	        )
  1011	        .await
  1012	}
  1013	
  1014	fn retain_recent_session_view(
  1015	    sessions: &Arc<ClientSessions>,
  1016	    workspaces: Option<&Arc<ClientWorkspaceModel>>,
  1017	    session_id: &api::SessionId,
  1018	) -> Option<RetainedRecentSession> {
  1019	    let listed_nonblank = sessions
  1020	        .list_snapshot()
  1021	        .by_id
  1022	        .get(session_id)
  1023	        .is_some_and(|summary| !summary.blank);
  1024	    let archived = workspaces.is_some_and(|workspaces| {
  1025	        workspaces
  1026	            .snapshot()
  1027	            .archived_session_ids
  1028	            .iter()
  1029	            .any(|archived| archived == session_id.as_str())
  1030	    });
  1031	    if !listed_nonblank || archived {
  1032	        return None;
  1033	    }
  1034	    let target = sessions
  1035	        .subagent_address(session_id)
  1036	        .map(SessionTarget::Subagent)
  1037	        .unwrap_or_else(|| SessionTarget::Session(session_id.clone()));
  1038	    sessions
  1039	        .retain(target, "recentViews", vec![], None, None)
  1040	        .ok()
  1041	        .map(RetainedRecentSession)
  1042	}
  1043	
  1044	fn install_session_runtime(
  1045	    runtime_entity: Entity<ChatRuntime>,
  1046	    sessions: std::sync::Arc<ClientSessions>,
  1047	    terminals: Arc<ClientTerminals>,
  1048	    session_id: api::SessionId,
  1049	    workspace_hint: Option<WorkspaceSessionHint>,
  1050	    cx: &mut App,
  1051	) {
  1052	    let Ok(reference) = sessions.retain(
  1053	        SessionTarget::Session(session_id.clone()),
  1054	        "mainView",
  1055	        vec!["conversation".into()],
  1056	        Some(true),
  1057	        None,
  1058	    ) else {
  1059	        let _ = runtime_entity.update(cx, |runtime, cx| {
  1060	            runtime.error = Some("Unable to retain session".into());
  1061	            cx.notify();
  1062	        });
  1063	        return;
  1064	    };
  1065	    let reference = Arc::new(reference);
  1066	    let entity = runtime_entity.clone();
  1067	    let generation = entity.update(cx, |runtime, cx| {
  1068	        let generation = runtime.session_generation.wrapping_add(1);
  1069	        runtime.session_generation = generation;
  1070	        let previous_session = runtime.active_session_id.clone();
  1071	        if previous_session.as_ref() != Some(&session_id) {
  1072	            // One bounded native recent view: evict the prior holder (or drop
  1073	            // the current target's helper reference because mainView owns it now).
  1074	            runtime.recent_session_view = None;
  1075	            runtime.recent_session_view = previous_session.and_then(|previous| {
  1076	                retain_recent_session_view(&sessions, runtime.workspaces.as_ref(), &previous)
  1077	                    .map(|reference| (previous, reference))
  1078	            });
  1079	        }
  1080	        if let Some(previous) = runtime.session_runtime.take() {
  1081	            drop(previous);
  1082	        }
  1083	        runtime.session_runtime =
  1084	            Some(SessionRuntimeOwner::new(generation, Arc::clone(&reference)));
  1085	        runtime.active_session_id = Some(session_id.clone());
  1086	        runtime.active_session_blank = if workspace_hint.is_some() {
  1087	            Some(true)
  1088	        } else {
  1089	            sessions
  1090	                .list_snapshot()
  1091	                .by_id
  1092	                .get(&session_id)
  1093	                .map(|summary| summary.blank)
  1094	        };
  1095	        runtime.session = None;
  1096	        runtime.sessions = Some(sessions.clone());
  1097	        runtime.terminals = Some(terminals.clone());
  1098	        let replace_hint = workspace_hint.is_some()
  1099	            || runtime
  1100	                .active_workspace_hint
  1101	                .as_ref()
  1102	                .map(|hint| &hint.session_id)
  1103	                != Some(&session_id);
  1104	        if replace_hint {
  1105	            runtime.active_workspace_hint = workspace_hint;
  1106	        }
  1107	        runtime.error = None;
  1108	        runtime.replace_window(Vec::new(), ComposerProjectionValues::default());
  1109	        cx.notify();
  1110	        generation
  1111	    });
  1112	
  1113	    let weak = entity.downgrade();
  1114	    let ready_reference = Arc::clone(&reference);
  1115	    let task = cx.spawn(async move |cx| match ready_reference.ready().await {
  1116	        Ok(binding) => {
  1117	            let source = binding.event_source.clone();
  1118	            let initial_window = source.snapshot();
  1119	            let initial_revision = initial_window.revision;
  1120	            let initial_entries = initial_window.entries;
  1121	            let initial_projections = composer_projection_values(&binding.session);
  1122	            let Some(entity) = weak.upgrade() else {
  1123	                return;
  1124	            };
  1125	            let published = entity
  1126	                .update(cx, |runtime, cx| {
  1127	                    if !runtime.owns_session_generation(generation) {
  1128	                        return false;
  1129	                    }
  1130	                    runtime.session = Some(binding.session.clone());
  1131	                    runtime.sessions = Some(sessions.clone());
  1132	                    runtime.terminals = Some(terminals.clone());
  1133	                    runtime.replace_window(initial_entries, initial_projections);
  1134	                    cx.notify();
  1135	                    true
  1136	                })
  1137	                .unwrap_or(false);
  1138	            if !published {
  1139	                return;
  1140	            }
  1141	            drop(entity);
  1142	
  1143	            let session = binding.session.clone();
  1144	            let watched_session_id = session_id.clone();
  1145	            cx.spawn(async move |cx| {
  1146	                // Coalesce synchronous event/projection publication into one
  1147	                // bounded notification. The latest window is reread once per
  1148	                // generation instead of cloning it on a fixed polling timer.
  1149	                let (notice_tx, mut notice_rx) = tokio::sync::mpsc::channel::<()>(1);
  1150	                let event_notice = notice_tx.clone();
  1151	                let unsubscribe_events = source.subscribe(Arc::new(move || {
  1152	                    let _ = event_notice.try_send(());
  1153	                }));
  1154	                let projection_notice = notice_tx.clone();
  1155	                let unsubscribe_projections =
  1156	                    session.projections.subscribe_any(Arc::new(move || {
  1157	                        let _ = projection_notice.try_send(());
  1158	                    }));
  1159	                let _ = notice_tx.try_send(());
  1160	                drop(notice_tx);
  1161	                let mut revision = initial_revision;
  1162	                let mut last_projections = Some(initial_projections);
  1163	                loop {
  1164	                    tokio::select! {
  1165	                        notice = notice_rx.recv() => {
  1166	                            if notice.is_none() {
  1167	                                break;
  1168	                            }
  1169	                        }
  1170	                        _ = gpui::Timer::after(std::time::Duration::from_secs(1)) => {}
  1171	                    }
  1172	                    while notice_rx.try_recv().is_ok() {}
  1173	                    let Some(entity) = weak.upgrade() else {
  1174	                        break;
  1175	                    };
  1176	                    let session_still_active = entity
  1177	                        .update(cx, |runtime, _| runtime.owns_session_generation(generation))
  1178	                        .unwrap_or(false);
  1179	                    if !session_still_active {
  1180	                        break;
  1181	                    }
  1182	                    let window = source.snapshot();
  1183	                    let projections = composer_projection_values(&session);
  1184	                    let events_changed = window.revision != revision;
  1185	                    let projections_changed = last_projections != Some(projections);
  1186	                    if !events_changed && !projections_changed {
  1187	                        continue;
  1188	                    }
  1189	                    revision = window.revision;
  1190	                    last_projections = Some(projections);
  1191	                    let entries = window.entries;
  1192	                    let keep_watching = entity
  1193	                        .update(cx, |runtime, cx| {
  1194	                            if !runtime.owns_session_generation(generation) {
  1195	                                return false;
  1196	                            }
  1197	                            runtime.replace_window(entries, projections);
  1198	                            cx.notify();
  1199	                            true
  1200	                        })
  1201	                        .unwrap_or(false);
  1202	                    if !keep_watching {
  1203	                        break;
  1204	                    }
  1205	                }
  1206	                unsubscribe_events();
  1207	                unsubscribe_projections();
  1208	            })
  1209	            .detach();
  1210	        }
  1211	        Err(error) => {
  1212	            let Some(entity) = weak.upgrade() else {
  1213	                return;
  1214	            };
  1215	            let _ = entity.update(cx, |runtime, cx| {
  1216	                if runtime.owns_session_generation(generation) {
  1217	                    runtime.error = Some(error);
  1218	                    cx.notify();
  1219	                }
  1220	            });
  1221	        }
  1222	    });
  1223	    let _ = entity.update(cx, |runtime, _cx| {
  1224	        if let Some(owner) = runtime.session_runtime.as_mut()
  1225	            && owner.generation == generation
  1226	        {
  1227	            owner.task = Some(task);
  1228	        }
  1229	    });
  1230	}
  1231	
  1232	/// Oracle `PluginArtworkTerminal`, converted as SVG bytes rather than redrawn with native shapes.
  1233	const TERMINAL_ARTWORK_SVG: &str = r##"<svg width="36" height="36" viewBox="0 0 36 36" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M10 11L16.606 17.606C16.6841 17.6841 16.6841 17.8107 16.606 17.8888L10 24.4948" stroke="#679EFE" stroke-width="3.5"/><path d="M20.1211 24.4946H26.8685" stroke="#679EFE" stroke-width="3.5"/></svg>"##;
  1234	
  1235	/// Oracle `CompassGlyph`, converted as SVG bytes rather than redrawn with native shapes.
  1236	const GUIDE_COMPASS_SVG: &str = r#"<svg width="16" height="16" viewBox="0 0 16 16" fill="none"><path d="M8 14C11.3137 14 14 11.3137 14 8C14 4.68629 11.3137 2 8 2C4.68629 2 2 4.68629 2 8C2 11.3137 4.68629 14 8 14Z" stroke="currentColor"/><path d="M10.6101 5.39014L8.99014 8.99014L5.39014 10.6101L7.01014 7.01014L10.6101 5.39014Z" fill="currentColor"/></svg>"#;
  1237	
  1238	/// Oracle `GuideArtworkFiles`, converted as SVG bytes rather than redrawn with native shapes.
  1239	const GUIDE_FILES_ARTWORK_SVG: &str = r##"<svg width="36" height="36" viewBox="0 0 36 36" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M10.7603 27.922H24.6817C26.3441 27.922 27.1753 27.922 27.8102 27.5984C28.3687 27.3139 28.8228 26.8598 29.1074 26.3012C29.4309 25.6663 29.4309 24.8351 29.4309 23.1727V15.4936" stroke="#FFCD78" stroke-width="1.97886"/><path d="M13.1597 8.07812C13.4182 8.07818 13.6727 8.14336 13.8989 8.26855L16.7554 9.84961C16.9817 9.97485 17.2369 10.041 17.4956 10.041H26.106C26.9492 10.0412 27.6323 10.7251 27.6323 11.5684V24.5371C27.6323 25.3805 26.9483 26.0645 26.105 26.0645H8.09619C7.25281 26.0645 6.56884 25.3805 6.56885 24.5371V9.60449C6.56909 8.76133 7.25297 8.07812 8.09619 8.07812H13.1597ZM9.81592 14.5508V16.5293H24.3999V14.5508H9.81592Z" fill="#FFBC4D"/></svg>"##;
  1240	
  1241	/// Oracle `GuideArtworkBrowser`, converted as SVG bytes rather than redrawn with native shapes.
  1242	const GUIDE_BROWSER_ARTWORK_SVG: &str = r##"<svg width="36" height="36" viewBox="0 0 36 36" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M17.9995 28.1465C23.6034 28.1465 28.1461 23.6038 28.1461 18C28.1461 12.3963 23.6034 7.85352 17.9995 7.85352C12.3958 7.85352 7.85303 12.3963 7.85303 18C7.85303 23.6038 12.3958 28.1465 17.9995 28.1465Z" stroke="#539CFA" stroke-width="2"/><path d="M8.57764 18H27.4211" stroke="#539CFA" stroke-width="2" stroke-linecap="square"/><path d="M17.999 28.1467C20.0576 28.1467 21.6228 23.6039 21.6228 18C21.6228 12.3963 20.0576 7.85352 17.999 7.85352" stroke="#539CFA" stroke-width="2"/><path d="M17.9992 28.1467C15.9407 28.1467 14.3755 23.6039 14.3755 18C14.3755 12.3963 15.9407 7.85352 17.9992 7.85352" stroke="#539CFA" stroke-width="2"/></svg>"##;
  1243	const GUIDE_MORE_ARTWORK_SVG: &str = r##"<svg width="22" height="22" viewBox="0 0 22 22" fill="none" xmlns="http://www.w3.org/2000/svg" stroke="#A6B2C7" stroke-width="1.38181"><path d="M5.45873 5.04102H7.90157C8.57615 5.04102 9.123 5.58787 9.123 6.26244V8.70528C9.123 9.37986 8.57615 9.92671 7.90157 9.92671H5.45873C4.78415 9.92671 4.2373 9.37986 4.2373 8.70528V6.26244C4.2373 5.58787 4.78415 5.04102 5.45873 5.04102Z"/><path d="M5.45873 12.9805H7.90157C8.57615 12.9805 9.123 13.5273 9.123 14.2019V16.6447C9.123 17.3193 8.57615 17.8662 7.90157 17.8662H5.45873C4.78415 17.8662 4.2373 17.3193 4.2373 16.6447V14.2019C4.2373 13.5273 4.78415 12.9805 5.45873 12.9805Z"/><path d="M13.3992 12.9805H15.842C16.5166 12.9805 17.0634 13.5273 17.0634 14.2019V16.6447C17.0634 17.3193 16.5166 17.8662 15.842 17.8662H13.3992C12.7246 17.8662 12.1777 17.3193 12.1777 16.6447V14.2019C12.1777 13.5273 12.7246 12.9805 13.3992 12.9805Z"/><path d="M15.0692 3.86523V6.91879M15.0692 6.91879V9.97235M15.0692 6.91879H12.0156M15.0692 6.91879H18.1227"/></svg>"##;
  1244	
  1245	/// Shell choices are Host-provided wire data displayed in one transient menu.
  1246	/// The count and complete retained text stay bounded even if a malformed Host
  1247	/// returns an unreasonable discovery result.
  1248	const MAX_TERMINAL_SHELLS: usize = 64;
  1249	const MAX_TERMINAL_SHELL_TEXT_BYTES: usize = 64 * 1024;
  1250	
  1251	fn terminal_shell_bytes(shell: &HostTerminalShell) -> usize {
  1252	    shell.path.len() + shell.name.len() + shell.args.iter().map(String::len).sum::<usize>()
  1253	}
  1254	
  1255	fn bounded_terminal_shells(shells: Vec<HostTerminalShell>) -> Vec<HostTerminalShell> {
  1256	    let mut bytes = 0usize;
  1257	    shells
  1258	        .into_iter()
  1259	        .take(MAX_TERMINAL_SHELLS)
  1260	        .filter(|shell| {
  1261	            let next = bytes.saturating_add(terminal_shell_bytes(shell));
  1262	            let allowed = next <= MAX_TERMINAL_SHELL_TEXT_BYTES;
  1263	            if allowed {
  1264	                bytes = next;
  1265	            }
  1266	            allowed
  1267	        })
  1268	        .collect()
  1269	}
  1270	
  1271	fn inline_svg(svg: &'static str, size: f32) -> gpui::Img {
  1272	    gpui::img(Arc::new(gpui::Image::from_bytes(
  1273	        gpui::ImageFormat::Svg,
  1274	        svg.as_bytes().to_vec(),
  1275	    )))
  1276	    .size(px(size))
  1277	    .flex_none()
  1278	}
  1279	
  1280	fn rgba_svg_hex(color: gpui::Rgba) -> String {
  1281	    format!(
  1282	        "#{:02X}{:02X}{:02X}",
  1283	        (color.r.clamp(0.0, 1.0) * 255.0).round() as u8,
  1284	        (color.g.clamp(0.0, 1.0) * 255.0).round() as u8,
  1285	        (color.b.clamp(0.0, 1.0) * 255.0).round() as u8,
  1286	    )
  1287	}
  1288	
  1289	fn inline_svg_current_color(svg: &str, size: f32, color: gpui::Rgba) -> gpui::Img {
  1290	    let recolored = svg.replace("currentColor", &rgba_svg_hex(color));
  1291	    gpui::img(Arc::new(gpui::Image::from_bytes(
  1292	        gpui::ImageFormat::Svg,
  1293	        recolored.into_bytes(),
  1294	    )))
  1295	    .size(px(size))
  1296	    .flex_none()
  1297	}
  1298	
  1299	fn ui_session_list(
  1300	    list: &api::SessionListState,
  1301	    current_session: Option<&api::SessionId>,
  1302	) -> ui_workspace_model::SessionListState {
  1303	    let by_id = list
  1304	        .by_id
  1305	        .iter()
  1306	        .map(|(id, summary)| {
  1307	            let projection_values = summary
  1308	                .projection_values
  1309	                .as_ref()
  1310	                .map(|values| {
  1311	                    values
  1312	                        .iter()
  1313	                        .filter_map(|(key, value)| {
  1314	                            value.as_str().map(|value| (key.clone(), value.to_owned()))
  1315	                        })
  1316	                        .collect()
  1317	                })
  1318	                .unwrap_or_default();
  1319	            let mut retained_by = summary.retained_by.clone();
  1320	            // The shell has one main selection even while controller retention
  1321	            // publication is converging through a selection handoff. Rebuild
  1322	            // that invariant deterministically: HashMap iteration must never
  1323	            // choose a stale main row and hide the current blank Session.
  1324	            retained_by.remove("mainView");
  1325	            if current_session == Some(id) {
  1326	                retained_by.insert("mainView".into(), 1);
  1327	            }
  1328	            (
  1329	                id.as_str().to_owned(),
  1330	                ui_workspace_model::SessionSummary {
  1331	                    id: id.as_str().to_owned(),
  1332	                    title: summary.title.clone(),
  1333	                    blank: summary.blank,
  1334	                    origin: summary
  1335	                        .origin
  1336	                        .map(|_| "subagent".to_owned())
  1337	                        .unwrap_or_default(),
  1338	                    running: summary.running,
  1339	                    updated_at: summary.updated_at.max(0) as u64,
  1340	                    cwd: summary.cwd.clone(),
  1341	                    retained_by,
  1342	                    projection_values,
  1343	                },
  1344	            )
  1345	        })
  1346	        .collect();
  1347	    let projections_by_session = list
  1348	        .projections_by_session
  1349	        .iter()
  1350	        .map(|(id, projection)| {
  1351	            let catalog = projection
  1352	                .values
  1353	                .get("subagentCatalog")
  1354	                .and_then(Value::as_array)
  1355	                .map(|entries| {
  1356	                    entries
  1357	                        .iter()
  1358	                        .filter_map(|entry| {
  1359	                            entry
  1360	                                .get("id")
  1361	                                .or_else(|| entry.get("sessionId"))
  1362	                                .and_then(Value::as_str)
  1363	                                .map(|id| ui_workspace_model::SubagentCatalogEntry {
  1364	                                    id: id.to_owned(),
  1365	                                })
  1366	                        })
  1367	                        .collect()
  1368	                })
  1369	                .unwrap_or_default();
  1370	            (
  1371	                id.as_str().to_owned(),
  1372	                ui_workspace_model::SessionProjectionValues {
  1373	                    subagent_catalog: catalog,
  1374	                },
  1375	            )
  1376	        })
  1377	        .collect();
  1378	    ui_workspace_model::SessionListState {
  1379	        ids: list.ids.iter().map(|id| id.as_str().to_owned()).collect(),
  1380	        by_id,
  1381	        projections_by_session,
  1382	        phase: match list.phase {
  1383	            api::SessionListPhase::Pending => ui_workspace_model::SnapshotPhase::Connecting,
  1384	            api::SessionListPhase::Ready => ui_workspace_model::SnapshotPhase::Ready,
  1385	        },
  1386	    }
  1387	}
  1388	
  1389	fn ui_workspace_views(
  1390	    snapshot: &workspace_api::WorkspaceSnapshot,
  1391	) -> Vec<ui_workspace_model::WorkspaceView> {
  1392	    snapshot
  1393	        .items
  1394	        .iter()
  1395	        .map(|workspace| ui_workspace_model::WorkspaceView {
  1396	            workspace_id: workspace.workspace_id.clone(),
  1397	            path: workspace.path.clone(),
  1398	            title: workspace.title.clone(),
  1399	            created_at: workspace.created_at.clone(),
  1400	            session_ids: workspace.session_ids.clone(),
  1401	        })
  1402	        .collect()
  1403	}
  1404	
  1405	fn project_browser_snapshot(
  1406	    session_list: &api::SessionListState,
  1407	    workspace_snapshot: Option<&workspace_api::WorkspaceSnapshot>,
  1408	    view_store: &WorkspaceViewStore,
  1409	    search_result_limit: usize,
  1410	    search_request: u64,
  1411	) -> BrowserSnapshot {
  1412	    let state = view_store.state();
  1413	    let (workspaces, archived_session_ids, pinned_session_ids, workspace_ready) =
  1414	        match workspace_snapshot {
  1415	            Some(snapshot) => (
  1416	                ui_workspace_views(snapshot),
  1417	                snapshot.archived_session_ids.clone(),
  1418	                snapshot.pinned_session_ids.clone(),
  1419	                matches!(snapshot.phase, workspace_api::WorkspaceListPhase::Ready)
  1420	                    && snapshot.state != workspace_api::WorkspaceLoadState::Loading,
  1421	            ),
  1422	            None => (Vec::new(), Vec::new(), Vec::new(), false),
  1423	        };
  1424	    let workspace_phase_ready = workspace_snapshot
  1425	        .is_some_and(|snapshot| matches!(snapshot.phase, workspace_api::WorkspaceListPhase::Ready));
  1426	    // The GPUI shell is the owner principal of its Host. Publish explicit access
  1427	    // snapshots rather than letting rows implicitly infer capability; viewer/principal
  1428	    // denial can therefore be projected through the same map without changing rows.
  1429	    let workspace_access = workspaces
  1430	        .iter()
  1431	        .map(|workspace| {
  1432	            (
  1433	                workspace.workspace_id.clone(),
  1434	                [
  1435	                    "session/create",
  1436	                    "workspace/insertBefore",
  1437	                    "workspace/rename",
  1438	                    "workspace/delete",
  1439	                ]
  1440	                .into_iter()
  1441	                .map(|endpoint| (endpoint.to_owned(), true))
  1442	                .collect(),
  1443	            )
  1444	        })
  1445	        .collect();
  1446	    let session_access = session_list
  1447	        .ids
  1448	        .iter()
  1449	        .map(|session_id| {
  1450	            (
  1451	                session_id.as_str().to_owned(),
  1452	                [
  1453	                    "workspace/pinSession",
  1454	                    "workspace/unpinSession",
  1455	                    "workspace/archiveSession",
  1456	                    "workspace/unarchiveSession",
  1457	                    "workspace/insertSessionBefore",
  1458	                    "session/rename",
  1459	                    "session/fork",
  1460	                ]
  1461	                .into_iter()
  1462	                .map(|endpoint| (endpoint.to_owned(), true))
  1463	                .collect(),
  1464	            )
  1465	        })
  1466	        .collect();
  1467	    BrowserSnapshot {
  1468	        wide: true,
  1469	        panel_active: false,
  1470	        list: ui_session_list(session_list, None),
  1471	        statuses: ui_workspace_model::SessionStatuses::new(),
  1472	        workspaces,
  1473	        workspace_ready,
  1474	        workspace_phase_ready,
  1475	        archived_session_ids,
  1476	        pinned_session_ids,
  1477	        group_by: state.group_by,
  1478	        order_by: state.order_by,
  1479	        archived_filter: state.archived_filter,
  1480	        group_expansion: state.group_expansion.clone(),
  1481	        session_order_by_account: state.session_order_by_account.clone(),
  1482	        directory_flow_available: true,
  1483	        search_result_limit,
  1484	        search_request,
  1485	        home: std::env::var("HOME")
  1486	            .ok()
  1487	            .filter(|home| !home.is_empty())
  1488	            .or_else(|| {
  1489	                std::env::var("USERPROFILE")
  1490	                    .ok()
  1491	                    .filter(|home| !home.is_empty())
  1492	            }),
  1493	        workspace_access,
  1494	        session_access,
  1495	        file_manager_available: true,
  1496	        finder_available: cfg!(target_os = "macos"),
  1497	        search_shortcut_keys: None,
  1498	        add_shortcut_keys: None,
  1499	    }
  1500	}
  1501	
  1502	fn active_browser_session_orders(snapshot: &BrowserSnapshot) -> HashMap<String, Vec<String>> {
  1503	    let current_blank = snapshot
  1504	        .list
  1505	        .main_session_id()
  1506	        .and_then(|id| snapshot.list.by_id.get(id))
  1507	        .filter(|summary| summary.blank)
  1508	        .map(|summary| summary.id.clone());
  1509	    let row_state = dsh_client_ui_workspace::units::u163a::tree::SessionRowState {
  1510	        pinned_session_ids: snapshot.pinned_session_ids.clone(),
  1511	        archived_session_ids: snapshot.archived_session_ids.clone(),
  1512	        archived_filter: snapshot.archived_filter,
  1513	    };
  1514	    let inputs = OrderingInputs {
  1515	        list: &snapshot.list,
  1516	        order_by: snapshot.order_by,
  1517	        session_order_by_account: &snapshot.session_order_by_account,
  1518	        row_state,
  1519	        current_blank,
  1520	    };
  1521	    let workspaces: Vec<_> = snapshot
  1522	        .workspaces
  1523	        .iter()
  1524	        .map(|workspace| {
  1525	            let mut ordered = workspace.clone();
  1526	            ordered.session_ids = ordered_workspace_sessions(workspace, &inputs);
  1527	            ordered
  1528	        })
  1529	        .collect();
  1530	    let ungrouped_members = ungrouped_member_ids(&snapshot.list, &snapshot.workspaces);
  1531	    let ungrouped = ordered_ungrouped_sessions(&ungrouped_members, &inputs);
  1532	    let flat = ordered_flat_sessions(&inputs);
  1533	    active_session_orders(&workspaces, &ungrouped, &flat)
  1534	}
  1535	
  1536	fn recent_workspace_id(
  1537	    workspaces: &[workspace_api::WorkspaceView],
  1538	    sessions: &api::SessionListState,
  1539	) -> Option<String> {
  1540	    let mut selected = None;
  1541	    let mut selected_time = i64::MIN;
  1542	    for workspace in workspaces {
  1543	        let mut latest = i64::MIN;
  1544	        for session_id in &workspace.session_ids {
  1545	            if let Some(summary) = sessions
  1546	                .by_id
  1547	                .get(&api::SessionId::new(session_id.as_str()))
  1548	            {
  1549	                latest = latest.max(summary.updated_at);
  1550	            }
  1551	        }
  1552	        if latest == i64::MIN {
  1553	            latest = chrono::DateTime::parse_from_rfc3339(&workspace.created_at)
  1554	                .map(|time| time.timestamp_millis())
  1555	                .unwrap_or(0);
  1556	        }
  1557	        if selected.is_none() || latest > selected_time {
  1558	            selected = Some(workspace.workspace_id.clone());
  1559	            selected_time = latest;
  1560	        }
  1561	    }
  1562	    selected
  1563	}
  1564	
  1565	async fn connect_workspace_session(
  1566	    sessions: Arc<ClientSessions>,
  1567	    workspaces: Arc<ClientWorkspaceModel>,
  1568	    workspace_id: String,
  1569	    agent_preset: Option<String>,
  1570	) -> Result<WorkspaceSessionHint, String> {
  1571	    let workspace_snapshot = workspaces.snapshot();
  1572	    let workspace = workspace_snapshot
  1573	        .items
  1574	        .iter()
  1575	        .find(|workspace| workspace.workspace_id == workspace_id)
  1576	        .cloned()
  1577	        .ok_or_else(|| format!("unknown workspace {workspace_id}"))?;
  1578	    let session_list = sessions.list_snapshot();
  1579	    let blank = session_list.ids.iter().find(|id| {
  1580	        let Some(summary) = session_list.by_id.get(*id) else {
  1581	            return false;
  1582	        };
  1583	        let listed = summary
  1584	            .projection_values
  1585	            .as_ref()
  1586	            .and_then(|values| values.get("agentPreset"))
  1587	            .and_then(Value::as_str);
  1588	        let preset_compatible = agent_preset
  1589	            .as_deref()
  1590	            .is_none_or(|wanted| listed.is_none_or(|listed| listed == wanted));
  1591	        summary.blank
  1592	            && preset_compatible
  1593	            && summary.cwd.as_deref() == Some(workspace.path.as_str())
  1594	            && workspace
  1595	                .session_ids
  1596	                .iter()
  1597	                .any(|member| member == id.as_str())
  1598	            && !workspace_snapshot
  1599	                .archived_session_ids
  1600	                .iter()
  1601	                .any(|archived| archived == id.as_str())
  1602	    });
  1603	    let session_id = sessions
  1604	        .create(api::SessionCreateRequest {
  1605	            workspace_id: Some(api::WorkspaceId::new(workspace.workspace_id.clone())),
  1606	            cwd: None,
  1607	            session_id: blank.cloned(),
  1608	            agent_preset,
  1609	        })
  1610	        .await
  1611	        .map_err(|error| error.to_string())?;
  1612	    Ok(WorkspaceSessionHint {
  1613	        session_id,
  1614	        workspace_id: workspace.workspace_id,
  1615	        path: workspace.path,
  1616	    })
  1617	}
  1618	
  1619	fn workspace_location_for_session(
  1620	    workspace_snapshot: &workspace_api::WorkspaceSnapshot,
  1621	    sessions: &api::SessionListState,
  1622	    session_id: &api::SessionId,
  1623	) -> Option<(String, String)> {
  1624	    if let Some(workspace) = workspace_snapshot.items.iter().find(|workspace| {
  1625	        workspace
  1626	            .session_ids
  1627	            .iter()
  1628	            .any(|id| id == session_id.as_str())
  1629	    }) {
  1630	        return Some((workspace.workspace_id.clone(), workspace.path.clone()));
  1631	    }
  1632	    let cwd = select_session_directory(sessions, session_id)?;
  1633	    workspace_snapshot
  1634	        .items
  1635	        .iter()
  1636	        .find(|workspace| workspace.path == cwd)
  1637	        .map(|workspace| (workspace.workspace_id.clone(), workspace.path.clone()))
  1638	}
  1639	
  1640	#[derive(Clone, Debug, PartialEq, Eq)]
  1641	enum FileWorkspaceTarget {
  1642	    Manual,
  1643	    Rooted { key: String, path: String },
  1644	    Unresolved,
  1645	}
  1646	
  1647	/// Resolve the file root owned by the active Session. The projected Session
  1648	/// working directory (then catalog cwd) is the access boundary, exactly as the
  1649	/// Host workspace-files scope resolves it. A matching Workspace path supplies
  1650	/// the stable workspace key; registered membership and creation hints bridge
  1651	/// catalog rows whose cwd projection has not arrived yet. A missing catalog
  1652	/// row is unresolved rather than a wrong root; only sessionless or explicitly
  1653	/// cwd-less state uses the launch root.
  1654	fn file_workspace_target_for_session(
  1655	    workspace_snapshot: Option<&workspace_api::WorkspaceSnapshot>,
  1656	    sessions: &api::SessionListState,
  1657	    active_session_id: Option<&api::SessionId>,
  1658	) -> FileWorkspaceTarget {
  1659	    let Some(session_id) = active_session_id else {
  1660	        return FileWorkspaceTarget::Manual;
  1661	    };
  1662	    if let Some(cwd) = select_session_directory(sessions, session_id) {
  1663	        if let Some(workspace) = workspace_snapshot.and_then(|snapshot| {
  1664	            snapshot
  1665	                .items
  1666	                .iter()
  1667	                .find(|workspace| workspace.path == cwd)
  1668	        }) {
  1669	            return FileWorkspaceTarget::Rooted {
  1670	                key: format!("workspace:{}", workspace.workspace_id),
  1671	                path: workspace.path.clone(),
  1672	            };
  1673	        }
  1674	        return FileWorkspaceTarget::Rooted {
  1675	            key: format!("cwd:{cwd}"),
  1676	            path: cwd,
  1677	        };
  1678	    }
  1679	    if let Some(workspace) = workspace_snapshot.and_then(|snapshot| {
  1680	        snapshot.items.iter().find(|workspace| {
  1681	            workspace
  1682	                .session_ids
  1683	                .iter()
  1684	                .any(|id| id == session_id.as_str())
  1685	        })
  1686	    }) {
  1687	        return FileWorkspaceTarget::Rooted {
  1688	            key: format!("workspace:{}", workspace.workspace_id),
  1689	            path: workspace.path.clone(),
  1690	        };
  1691	    }
  1692	    if sessions.by_id.contains_key(session_id) {
  1693	        FileWorkspaceTarget::Manual
  1694	    } else {
  1695	        FileWorkspaceTarget::Unresolved
  1696	    }
  1697	}
  1698	
  1699	fn file_workspace_target_with_hint(
  1700	    workspace_hint: Option<&WorkspaceSessionHint>,
  1701	    workspace_snapshot: Option<&workspace_api::WorkspaceSnapshot>,
  1702	    sessions: &api::SessionListState,
  1703	    active_session_id: Option<&api::SessionId>,
  1704	) -> FileWorkspaceTarget {
  1705	    let target = file_workspace_target_for_session(workspace_snapshot, sessions, active_session_id);
  1706	    if matches!(target, FileWorkspaceTarget::Rooted { .. }) {
  1707	        return target;
  1708	    }
  1709	    if let Some(hint) = workspace_hint {
  1710	        if Some(&hint.session_id) == active_session_id {
  1711	            return FileWorkspaceTarget::Rooted {
  1712	                key: format!("workspace:{}", hint.workspace_id),
  1713	                path: hint.path.clone(),
  1714	            };
  1715	        }
  1716	    }
  1717	    target
  1718	}
  1719	
  1720	#[derive(Clone)]
  1721	pub(crate) struct HostBridge {
  1722	    pub(crate) backend: Option<Arc<BackendController<ProcessBackend>>>,
  1723	    pub(crate) backend_error: Option<String>,
  1724	    pub(crate) runtime: tokio::runtime::Handle,
  1725	}
  1726	
  1727	#[derive(Clone, Debug)]
  1728	pub(crate) struct HostRpcError {
  1729	    pub code: String,
  1730	    pub message: String,
  1731	    pub details: Value,
  1732	}
  1733	
  1734	impl HostRpcError {
  1735	    fn transport(message: impl Into<String>) -> Self {
  1736	        Self {
  1737	            code: "transport/unavailable".into(),
  1738	            message: message.into(),
  1739	            details: json!({}),
  1740	        }
  1741	    }
  1742	
  1743	    fn describe(&self) -> String {
  1744	        format!("{}: {}", self.code, self.message)
  1745	    }
  1746	}
  1747	
  1748	#[derive(Debug)]
  1749	struct HostEvent {
  1750	    method: &'static str,
  1751	    result: Result<Value, String>,
  1752	}
  1753	
  1754	#[derive(Debug)]
  1755	struct SettingsDescribeFailure {
  1756	    message: String,
  1757	    transport: bool,
  1758	}
  1759	
  1760	/// Authorized account-notification Remote facade. It reuses the authenticated
  1761	/// Host bridge and keeps server-authored rosters inside the same small account
  1762	/// detail budget before they enter the lifecycle or render store.
  1763	struct NativeNotificationRemote {
  1764	    bridge: HostBridge,
  1765	    locale: Arc<std::sync::Mutex<String>>,
  1766	}
  1767	
  1768	fn notification_client_metadata(locale: &str) -> Value {
  1769	    json!({
  1770	        "version": env!("CARGO_PKG_VERSION"),
  1771	        "locale": locale,
  1772	        "timezoneOffsetSeconds": chrono::Local::now().offset().local_minus_utc(),
  1773	    })
  1774	}
  1775	
  1776	#[async_trait::async_trait]
  1777	impl NotificationRemote for NativeNotificationRemote {
  1778	    async fn read(&self, locale: &str) -> anyhow::Result<Option<AccountNotificationBatch>> {
  1779	        if let Ok(mut active) = self.locale.lock() {
  1780	            *active = locale.to_owned();
  1781	        }
  1782	        let Some(backend) = self.bridge.backend.clone() else {
  1783	            anyhow::bail!("desktop backend is unavailable");
  1784	        };
  1785	        let value = host_rpc_named(
  1786	            &backend,
  1787	            "account/getNotifications",
  1788	            json!({ "client": notification_client_metadata(locale) }),
  1789	        )
  1790	        .await
  1791	        .map_err(|error| anyhow::anyhow!(error))?;
  1792	        if value.is_null() {
  1793	            return Ok(None);
  1794	        }
  1795	        if !HarnessShell::account_detail_allowed(&value) {
  1796	            anyhow::bail!("notification batch exceeded budget");
  1797	        }
  1798	        Ok(Some(serde_json::from_value(value)?))
  1799	    }
  1800	
  1801	    async fn read_content(
  1802	        &self,
  1803	        id: &AccountNotificationId,
  1804	        locale: &str,
  1805	    ) -> anyhow::Result<Option<account_notifications::AccountNotification>> {
  1806	        let Some(backend) = self.bridge.backend.clone() else {
  1807	            anyhow::bail!("desktop backend is unavailable");
  1808	        };
  1809	        let value = host_rpc_named(
  1810	            &backend,
  1811	            "account/getNotificationContent",
  1812	            json!({
  1813	                "id": id.as_str(),
  1814	                "client": notification_client_metadata(locale),
  1815	            }),
  1816	        )
  1817	        .await
  1818	        .map_err(|error| anyhow::anyhow!(error))?;
  1819	        if value.is_null() {
  1820	            return Ok(None);
  1821	        }
  1822	        if !HarnessShell::account_detail_allowed(&value) {
  1823	            anyhow::bail!("notification content exceeded budget");
  1824	        }
  1825	        Ok(Some(serde_json::from_value(value)?))
  1826	    }
  1827	
  1828	    async fn report_event(
  1829	        &self,
  1830	        id: &AccountNotificationId,
  1831	        event: AccountNotificationEvent,
  1832	    ) -> anyhow::Result<bool> {
  1833	        let Some(backend) = self.bridge.backend.clone() else {
  1834	            anyhow::bail!("desktop backend is unavailable");
  1835	        };
  1836	        host_rpc_named(
  1837	            &backend,
  1838	            "account/reportNotificationEvent",
  1839	            json!({
  1840	                "id": id.as_str(),
  1841	                "event": event,
  1842	                "client": notification_client_metadata(
  1843	                    &self.locale.lock().map(|locale| locale.clone()).unwrap_or_default(),
  1844	                ),
  1845	            }),
  1846	        )
  1847	        .await
  1848	        .map_err(|error| anyhow::anyhow!(error))?
  1849	        .as_bool()
  1850	        .ok_or_else(|| anyhow::anyhow!("invalid notification report response"))
  1851	    }
  1852	}
  1853	
  1854	const COMPACTION_OPEN_EVENT: &str = "compaction/open";
  1855	const COMPACTION_SETTLED_EVENT: &str = "compaction/settled";
  1856	const MAX_COMPACTION_PREVIEW_BYTES: usize = 256 * 1024;
  1857	const MAX_COMPACTION_PREVIEW_TABS: usize = 16;
  1858	
  1859	fn clip_text_bytes(text: &mut String, max_bytes: usize) {
  1860	    if text.len() <= max_bytes {
  1861	        return;
  1862	    }
  1863	    let mut end = max_bytes.saturating_sub(1);
  1864	    while !text.is_char_boundary(end) {
  1865	        end -= 1;
  1866	    }
  1867	    text.truncate(end);
  1868	    text.push('…');
  1869	}
  1870	
  1871	/// Session-history backend used by the canonical compaction preview opener.
  1872	/// It retains no event payload beyond the current RPC future; the opened
  1873	/// Markdown is owned by the sidebar tab and dropped when that tab closes.
  1874	struct NativeCompactionBackend {
  1875	    client: remote::HostUnaryClient,
  1876	    sessions: Arc<ClientSessions>,
  1877	    events: mpsc::Sender<HostEvent>,
  1878	}
  1879	
  1880	#[async_trait]
  1881	impl CompactionPreviewBackend for NativeCompactionBackend {
  1882	    fn subagent_address(&self, session_id: &str) -> Option<SubagentSessionAddress> {
  1883	        let address = self
  1884	            .sessions
  1885	            .subagent_address(&api::SessionId::from(session_id))?;
  1886	        let mode = serde_json::to_value(address.mode)
  1887	            .ok()
  1888	            .and_then(|value| value.as_str().map(str::to_owned))
  1889	            .unwrap_or_else(|| "unknown".into());
  1890	        Some(SubagentSessionAddress {
  1891	            parent_session_id: address.parent_session_id.to_string(),
  1892	            child_session_id: address.child_session_id.to_string(),
  1893	            mode,
  1894	        })
  1895	    }
  1896	
  1897	    async fn events_through(
  1898	        &self,
  1899	        address: &CompactionSessionAddress,
  1900	        summary_seq: u64,
  1901	    ) -> Result<Vec<CompactionEventRecord>, CompactionEventsFailure> {
  1902	        let address = match address {
  1903	            CompactionSessionAddress::Session { session_id } => api::SessionAddress::Session {
  1904	                session_id: api::SessionId::from(session_id.as_str()),
  1905	            },
  1906	            CompactionSessionAddress::Subagent(child) => api::SessionAddress::Subagent {
  1907	                parent_session_id: api::SessionId::from(child.parent_session_id.as_str()),
  1908	                child_session_id: api::SessionId::from(child.child_session_id.as_str()),
  1909	                mode: match child.mode.as_str() {
  1910	                    "one-shot" => api::SubagentMode::OneShot,
  1911	                    "continuable" => api::SubagentMode::Continuable,
  1912	                    "external" => api::SubagentMode::External,
  1913	                    _ => api::SubagentMode::Unknown,
  1914	                },
  1915	            },
  1916	        };
  1917	        let request = api::SessionPageRequest {
  1918	            address,
  1919	            through_seq: Some(summary_seq as i64),
  1920	            before_seq: None,
  1921	            max_messages: Some(1),
  1922	            turn_window: None,
  1923	        };
  1924	        let page = self
  1925	            .client
  1926	            .session_events_page(&request)
  1927	            .await
  1928	            .map_err(|error| CompactionEventsFailure(error.message))?;
  1929	        Ok(page
  1930	            .records
  1931	            .into_iter()
  1932	            .map(|record| CompactionEventRecord {
  1933	                seq: record.event.seq.max(0) as u64,
  1934	                event_type: record.event.event_type,
  1935	                data: record.event.data,
  1936	            })
  1937	            .collect())
  1938	    }
  1939	
  1940	    fn open_summary_markdown(&self, key: String, mut markdown: String) {
  1941	        clip_text_bytes(&mut markdown, MAX_COMPACTION_PREVIEW_BYTES);
  1942	        let _ = self.events.send(HostEvent {
  1943	            method: COMPACTION_OPEN_EVENT,
  1944	            result: Ok(json!({"key": key, "markdown": markdown})),
  1945	        });
  1946	    }
  1947	}
  1948	
  1949	fn sidebar_right_body(
  1950	    pane: &dsh_client_ui_sidebar_right::units::u161a::SidebarPaneState,
  1951	    _cx: &mut Context<SidebarRightView>,
  1952	) -> SharedString {
  1953	    let Some(active) = pane.active.as_deref() else {
  1954	        return SharedString::from("");
  1955	    };
  1956	    pane.tabs
  1957	        .iter()
  1958	        .find(|tab| {
  1959	            tab.id == "compaction-summary"
  1960	                && dsh_client_ui_sidebar_right::units::u161a::occurrence_key(tab) == active
  1961	        })
  1962	        .and_then(|tab| tab.resource.clone())
  1963	        .unwrap_or_default()
  1964	        .into()
  1965	}
  1966	
  1967	impl HostBridge {
  1968	    fn spawn_rpc(&self, method: &'static str, args: Vec<Value>, events: mpsc::Sender<HostEvent>) {
  1969	        let Some(backend) = self.backend.clone() else {
  1970	            let _ = events.send(HostEvent {
  1971	                method,
  1972	                result: Err("desktop backend is unavailable".into()),
  1973	            });
  1974	            return;
  1975	        };
  1976	        self.runtime.spawn(async move {
  1977	            let result = host_rpc(&backend, method, args).await;
  1978	            let _ = events.send(HostEvent { method, result });
  1979	        });
  1980	    }
  1981	
  1982	    fn spawn_rpc_named(&self, method: &'static str, args: Value, events: mpsc::Sender<HostEvent>) {
  1983	        let Some(backend) = self.backend.clone() else {
  1984	            let _ = events.send(HostEvent {
  1985	                method,
  1986	                result: Err("desktop backend is unavailable".into()),
  1987	            });
  1988	            return;
  1989	        };
  1990	        self.runtime.spawn(async move {
  1991	            let result = host_rpc_named(&backend, method, args).await;
  1992	            let _ = events.send(HostEvent { method, result });
  1993	        });
  1994	    }
  1995	    /// Positional generated-Remote call bridged from the Host Tokio runtime
  1996	    /// into a local future. GPUI feature controllers may await it without a
  1997	    /// Tokio reactor in their own executor context.
  1998	    pub(crate) fn rpc_local(
  1999	        &self,
  2000	        method: &'static str,
  2001	        args: Vec<Value>,
  2002	    ) -> LocalBoxFuture<'static, Result<Value, HostRpcError>> {
  2003	        let Some(backend) = self.backend.clone() else {
  2004	            return async move { Err(HostRpcError::transport("desktop backend is unavailable")) }
  2005	                .boxed_local();
  2006	        };
  2007	        let task = self
  2008	            .runtime
  2009	            .spawn(async move { host_rpc_typed(&backend, method, args).await });
  2010	        async move {
  2011	            task.await
  2012	                .map_err(|error| HostRpcError::transport(format!("Host task failed: {error}")))?
  2013	        }
  2014	        .boxed_local()
  2015	    }
  2016	
  2017	    /// Generated-Remote call whose arguments already have their exact wire
  2018	    /// field names. Typert payloads are objects, not positional arrays.
  2019	    pub(crate) fn rpc_local_object(
  2020	        &self,
  2021	        method: &'static str,
  2022	        args: Value,
  2023	    ) -> LocalBoxFuture<'static, Result<Value, HostRpcError>> {
  2024	        let Some(backend) = self.backend.clone() else {
  2025	            return async move { Err(HostRpcError::transport("desktop backend is unavailable")) }
  2026	                .boxed_local();
  2027	        };
  2028	        let task = self
  2029	            .runtime
  2030	            .spawn(async move { host_rpc_named_typed(&backend, method, args).await });
  2031	        async move {
  2032	            task.await
  2033	                .map_err(|error| HostRpcError::transport(format!("Host task failed: {error}")))?
  2034	        }
  2035	        .boxed_local()
  2036	    }
  2037	
  2038	    /// Subscribe to the Host `$events` stream and republish each emit frame on
  2039	    /// the shell's local event channel. The stream reconnects with bounded
  2040	    /// backoff so restart/sync notices survive Host reloads.
  2041	    pub(crate) fn spawn_events_stream(&self, events: mpsc::Sender<HostEvent>) {
  2042	        let Some(backend) = self.backend.clone() else {
  2043	            return;
  2044	        };
  2045	        self.runtime.spawn(async move {
  2046	            let mut failures = 0_u32;
  2047	            loop {
  2048	                let connected: Result<(), String> = async {
  2049	                    let Some((_, process_backend)) = backend.host() else {
  2050	                        return Err("desktop backend is not ready".to_owned());
  2051	                    };
  2052	                    let process = process_backend
  2053	                        .process()
  2054	                        .ok_or_else(|| "desktop host process is not ready".to_owned())?;
  2055	                    let mut ready_receiver = process.ready_receiver();
  2056	                    let ready = ready_receiver
  2057	                        .wait_for(Option::is_some)
  2058	                        .await
  2059	                        .map_err(|_| "desktop host readiness channel closed".to_owned())?
  2060	                        .clone()
  2061	                        .expect("ready receiver settled")
  2062	                        .map_err(|error| error.to_string())?;
  2063	                    let request = remote::mux_request(&ready.url, &ready.authentication_cookie)
  2064	                        .map_err(|error| error.to_string())?;
  2065	                    let (socket, _) = tokio_tungstenite::connect_async(request)
  2066	                        .await
  2067	                        .map_err(|error| error.to_string())?;
  2068	                    let (mut writer, mut reader) = socket.split();
  2069	                    let open = json!({
  2070	                        "type": "open",
  2071	                        "streamId": uuid::Uuid::new_v4().to_string(),
  2072	                        "endpoint": "$events",
  2073	                        "payload": { "args": {} },
  2074	                    });
  2075	                    writer
  2076	                        .send(tokio_tungstenite::tungstenite::Message::Text(
  2077	                            open.to_string().into(),
  2078	                        ))
  2079	                        .await
  2080	                        .map_err(|error| error.to_string())?;
  2081	                    // A replacement generation cannot replay notifications missed while
  2082	                    // the socket was down. Ask lifecycle subscribers to reconcile their
  2083	                    // baseline once the new logical stream is open.
  2084	                    let _ = events.send(HostEvent {
  2085	                        method: "$events",
  2086	                        result: Ok(json!({
  2087	                            "event": "plugin-manager/changed",
  2088	                            "args": [{ "reason": "connection-replaced" }],
  2089	                        })),
  2090	                    });
  2091	                    while let Some(message) = reader.next().await {
  2092	                        let Ok(tokio_tungstenite::tungstenite::Message::Text(text)) = message
  2093	                        else {
  2094	                            continue;
  2095	                        };
  2096	                        let Ok(frame) = serde_json::from_str::<Value>(&text) else {
  2097	                            continue;
  2098	                        };
  2099	                        if frame.get("type").and_then(Value::as_str) != Some("item") {
  2100	                            continue;
  2101	                        }
  2102	                        let value = frame.get("value").cloned().unwrap_or(Value::Null);
  2103	                        if value.get("type").and_then(Value::as_str) != Some("emit") {
  2104	                            continue;
  2105	                        }
  2106	                        if events
  2107	                            .send(HostEvent {
  2108	                                method: "$events",
  2109	                                result: Ok(json!({
  2110	                                    "event": value.get("event").cloned().unwrap_or(Value::Null),
  2111	                                    "args": value.get("args").cloned().unwrap_or(Value::Null),
  2112	                                })),
  2113	                            })
  2114	                            .is_err()
  2115	                        {
  2116	                            return Err("shell event receiver closed".to_owned());
  2117	                        }
  2118	                    }
  2119	                    Err("Host events stream closed".to_owned())
  2120	                }
  2121	                .await;
  2122	                if connected
  2123	                    .as_ref()
  2124	                    .err()
  2125	                    .is_some_and(|error| error == "shell event receiver closed")
  2126	                {
  2127	                    break;
  2128	                }
  2129	                failures = failures.saturating_add(1).min(6);
  2130	                tokio::time::sleep(Duration::from_millis(250 * u64::from(failures))).await;
  2131	            }
  2132	        });
  2133	    }
  2134	
  2135	    /// Probe the served Host index for its published boot release and report
  2136	    /// it as a `shell/hostBootProbe` event: the decoded release JSON, null
  2137	    /// when the Host publishes none, or an Err when the probe never read the
  2138	    /// index (which is no evidence about the Host release at all).
  2139	    fn spawn_boot_probe(&self, events: mpsc::Sender<HostEvent>) {
  2140	        const METHOD: &'static str = "shell/hostBootProbe";
  2141	        let Some(backend) = self.backend.clone() else {
  2142	            return;
  2143	        };
  2144	        self.runtime.spawn(async move {
  2145	            let result = host_boot_release(&backend)
  2146	                .await
  2147	                .map(|release| match release {
  2148	                    Some(release) => json!({
  2149	                        "version": release.version,
  2150	                        "commit": release.commit,
  2151	                    }),
  2152	                    None => Value::Null,
  2153	                });
  2154	            let _ = events.send(HostEvent {
  2155	                method: METHOD,
  2156	                result,
  2157	            });
  2158	        });
  2159	    }
  2160	}
  2161	
  2162	fn permission_catalog_text(
  2163	    preset: &Value,
  2164	    key: &str,
  2165	    budget: usize,
  2166	    total_text: &mut usize,
  2167	) -> Result<String, String> {
  2168	    const TOTAL_TEXT_BUDGET: usize = 64 * 1024;
  2169	
  2170	    let text = preset
  2171	        .get(key)
  2172	        .and_then(Value::as_str)
  2173	        .ok_or_else(|| format!("permission preset missing {key}"))?;
  2174	    if text.len() > budget {
  2175	        return Err("permission catalog exceeded the shell text memory budget".into());
  2176	    }
  2177	    *total_text = total_text.saturating_add(text.len());
  2178	    if *total_text > TOTAL_TEXT_BUDGET {
  2179	        return Err("permission catalog exceeded the shell catalog memory budget".into());
  2180	    }
  2181	    Ok(text.to_owned())
  2182	}
  2183	
  2184	fn parse_permission_catalog(value: Value) -> Result<permission_domain::Catalog, String> {
  2185	    const OPTION_BUDGET: usize = 64;
  2186	    const TEXT_BUDGET: usize = 4 * 1024;
  2187	    const DESCRIPTION_BUDGET: usize = 8 * 1024;
  2188	    const TOTAL_TEXT_BUDGET: usize = 64 * 1024;
  2189	
  2190	    let mut total_text = 0usize;
  2191	    let mut presets = |key: &str| -> Result<Vec<PermissionPreset>, String> {
  2192	        let rows = value
  2193	            .get(key)
  2194	            .and_then(Value::as_array)
  2195	            .ok_or_else(|| format!("permission catalog missing {key}"))?;
  2196	        if rows.len() > OPTION_BUDGET {
  2197	            return Err(format!(
  2198	                "permission catalog exceeded the {OPTION_BUDGET}-option shell memory budget"
  2199	            ));
  2200	        }
  2201	        rows.iter()
  2202	            .map(|preset| {
  2203	                let description = preset.get("description").and_then(Value::as_str);
  2204	                if let Some(description) = description {
  2205	                    if description.len() > DESCRIPTION_BUDGET {
  2206	                        return Err(
  2207	                            "permission catalog exceeded the shell description memory budget"
  2208	                                .into(),
  2209	                        );
  2210	                    }
  2211	                    total_text = total_text.saturating_add(description.len());
  2212	                    if total_text > TOTAL_TEXT_BUDGET {
  2213	                        return Err(
  2214	                            "permission catalog exceeded the shell catalog memory budget".into(),
  2215	                        );
  2216	                    }
  2217	                }
  2218	                Ok(PermissionPreset {
  2219	                    value: permission_catalog_text(preset, "value", TEXT_BUDGET, &mut total_text)?,
  2220	                    name: permission_catalog_text(preset, "name", TEXT_BUDGET, &mut total_text)?,
  2221	                    description: description.map(str::to_owned),
  2222	                })
  2223	            })
  2224	            .collect()
  2225	    };
  2226	    let catalog = permission_domain::Catalog {
  2227	        session_options: presets("options")?,
  2228	        default_options: presets("defaultOptions")?,
  2229	        default_preset: {
  2230	            let default = value
  2231	                .get("defaultPreset")
  2232	                .and_then(Value::as_str)
  2233	                .ok_or_else(|| "permission catalog missing defaultPreset".to_owned())?;
  2234	            if default.len() > TEXT_BUDGET {
  2235	                return Err("permission catalog exceeded the shell text memory budget".into());
  2236	            }
  2237	            default.to_owned()
  2238	        },
  2239	    };
  2240	    Ok(catalog)
  2241	}
  2242	
  2243	/// Generated `settings/mutate` arguments. Optional revisions are absent from
  2244	/// the object, matching the oracle's `undefined` wire semantics exactly.
  2245	pub(crate) fn settings_mutate_args(ns: &str, ops: Value, expected_revision: Option<u64>) -> Value {
  2246	    let mut args = json!({ "ns": ns, "ops": ops });
  2247	    if let Some(revision) = expected_revision {
  2248	        args["expectedRevision"] = json!(revision);
  2249	    }
  2250	    args
  2251	}
  2252	
  2253	fn permission_mutation_args(mutation: &PermissionMutation) -> Value {
  2254	    settings_mutate_args(
  2255	        "permission",
  2256	        json!([{ "op": "set", "path": ["defaultPreset"], "value": mutation.preset.clone() }]),
  2257	        mutation.settings_revision,
  2258	    )
  2259	}
  2260	
  2261	async fn permission_event_generation(
  2262	    bridge: &HostBridge,
  2263	    events: &mpsc::Sender<HostEvent>,
  2264	    invalidation_pending: &Arc<AtomicBool>,
  2265	    settings_invalidation_pending: &Arc<AtomicBool>,
  2266	) -> Result<(), HostRpcError> {
  2267	    use tokio_tungstenite::tungstenite::Message;
  2268	
  2269	    let backend = bridge
  2270	        .backend
  2271	        .clone()
  2272	        .ok_or_else(|| HostRpcError::transport("desktop backend is unavailable"))?;
  2273	    let (base_url, cookie) = host_ready_metadata(&backend).await?;
  2274	    let request = remote::mux_request(&base_url, &cookie).map_err(|error| {
  2275	        HostRpcError::transport(format!("Remote event request failed: {error}"))
  2276	    })?;
  2277	    let socket_config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
  2278	        .read_buffer_size(16 * 1024)
  2279	        .write_buffer_size(8 * 1024)
  2280	        .max_write_buffer_size(64 * 1024)
  2281	        .max_message_size(Some(64 * 1024))
  2282	        .max_frame_size(Some(16 * 1024));
  2283	    let (socket, _) =
  2284	        tokio_tungstenite::connect_async_with_config(request, Some(socket_config), false)
  2285	            .await
  2286	            .map_err(|error| {
  2287	                HostRpcError::transport(format!("Remote event socket failed: {error}"))
  2288	            })?;
  2289	    let (mut writer, mut reader) = socket.split();
  2290	    let stream_id = uuid::Uuid::new_v4().to_string();
  2291	    let open = json!({
  2292	        "type": "open",
  2293	        "streamId": stream_id.clone(),
  2294	        "endpoint": "$events",
  2295	        "payload": { "args": {} },
  2296	    });
  2297	    writer
  2298	        .send(Message::Text(open.to_string().into()))
  2299	        .await
  2300	        .map_err(|error| HostRpcError::transport(format!("Remote event open failed: {error}")))?;
  2301	    let mut ready = false;
  2302	    while let Some(message) = reader.next().await {
  2303	        let message = message.map_err(|error| {
  2304	            HostRpcError::transport(format!("Remote event read failed: {error}"))
  2305	        })?;
  2306	        let Message::Text(text) = message else {
  2307	            if matches!(message, Message::Close(_)) {
  2308	                break;
  2309	            }
  2310	            continue;
  2311	        };
  2312	        let frame: Value = serde_json::from_str(&text).map_err(|error| {
  2313	            HostRpcError::transport(format!("Remote event frame was invalid JSON: {error}"))
  2314	        })?;
  2315	        if frame.get("streamId").and_then(Value::as_str) != Some(stream_id.as_str()) {
  2316	            continue;
  2317	        }
  2318	        match frame.get("type").and_then(Value::as_str) {
  2319	            Some("item") => {
  2320	                let value = frame.get("value").cloned().unwrap_or(Value::Null);
  2321	                if !ready {
  2322	                    if value.get("type").and_then(Value::as_str) != Some("ready") {
  2323	                        return Err(HostRpcError::transport(
  2324	                            "Remote event stream did not begin with ready",
  2325	                        ));
  2326	                    }
  2327	                    ready = true;
  2328	                    let _ = events.send(HostEvent {
  2329	                        method: "permissionPresets/events-ready",
  2330	                        result: Ok(Value::Null),
  2331	                    });
  2332	                    continue;
  2333	                }
  2334	                if value.get("type").and_then(Value::as_str) == Some("emit") {
  2335	                    let (method, pending) = match value.get("event").and_then(Value::as_str) {
  2336	                        Some("permission-presets/catalog-changed") => {
  2337	                            ("permission-presets/catalog-changed", invalidation_pending)
  2338	                        }
  2339	                        Some("settings/document-updated") => {
  2340	                            ("settings/document-updated", settings_invalidation_pending)
  2341	                        }
  2342	                        _ => continue,
  2343	                    };
  2344	                    if !pending.swap(true, Ordering::SeqCst)
  2345	                        && events
  2346	                            .send(HostEvent {
  2347	                                method,
  2348	                                result: Ok(Value::Null),
  2349	                            })
  2350	                            .is_err()
  2351	                    {
  2352	                        pending.store(false, Ordering::SeqCst);
  2353	                        return Err(HostRpcError::transport(
  2354	                            "Remote event listener receiver is closed",
  2355	                        ));
  2356	                    }
  2357	                }
  2358	            }
  2359	            Some("error") => {
  2360	                let message = frame
  2361	                    .get("error")
  2362	                    .and_then(|error| error.get("message"))
  2363	                    .and_then(Value::as_str)
  2364	                    .unwrap_or("Remote event stream failed");
  2365	                return Err(HostRpcError::transport(message.to_owned()));
  2366	            }
  2367	            Some("end") => {
  2368	                return Err(HostRpcError::transport(
  2369	                    "Remote event stream ended unexpectedly",
  2370	                ));
  2371	            }
  2372	            _ => {}
  2373	        }
  2374	    }
  2375	    Err(HostRpcError::transport(
  2376	        "Remote event stream carrier disconnected",
  2377	    ))
  2378	}
  2379	
  2380	fn start_permission_event_listener(
  2381	    bridge: HostBridge,
  2382	    events: mpsc::Sender<HostEvent>,
  2383	    invalidation_pending: Arc<AtomicBool>,
  2384	    settings_invalidation_pending: Arc<AtomicBool>,
  2385	) {
  2386	    let runtime = bridge.runtime.clone();
  2387	    runtime.spawn(async move {
  2388	        loop {
  2389	            let _ = permission_event_generation(
  2390	                &bridge,
  2391	                &events,
  2392	                &invalidation_pending,
  2393	                &settings_invalidation_pending,
  2394	            )
  2395	            .await;
  2396	            tokio::time::sleep(Duration::from_millis(500)).await;
  2397	        }
  2398	    });
  2399	}
  2400	
  2401	async fn host_origin(
  2402	    backend: &Arc<BackendController<ProcessBackend>>,
  2403	) -> Result<String, HostRpcError> {
  2404	    let (_, process_backend) = backend
  2405	        .host()
  2406	        .ok_or_else(|| HostRpcError::transport("desktop backend is not ready"))?;
  2407	    let process = process_backend
  2408	        .process()
  2409	        .ok_or_else(|| HostRpcError::transport("desktop host process is not ready"))?;
  2410	    let mut ready_receiver = process.ready_receiver();
  2411	    let ready = ready_receiver
  2412	        .wait_for(Option::is_some)
  2413	        .await
  2414	        .map_err(|_| HostRpcError::transport("desktop host readiness channel closed"))?
  2415	        .clone()
  2416	        .expect("ready receiver settled")
  2417	        .map_err(|error| HostRpcError::transport(error.to_string()))?;
  2418	    let url = reqwest::Url::parse(&ready.url)
  2419	        .map_err(|error| HostRpcError::transport(format!("invalid Host URL: {error}")))?;
  2420	    Ok(url.origin().ascii_serialization())
  2421	}
  2422	
  2423	/// Byte ceiling for one probed index page; the boot row sits in the head of
  2424	/// a small document, so anything past the budget is truncated before parsing
  2425	/// rather than retained whole.
  2426	const BOOT_PROBE_BUDGET: usize = 1024 * 1024;
  2427	
  2428	/// Fetch the Host index page and decode the boot release its injections
  2429	/// publish. Errors mean the index could not be read at all; `Ok(None)` means
  2430	/// the read Host publishes no release identity.
  2431	async fn host_boot_release(
  2432	    backend: &Arc<BackendController<ProcessBackend>>,
  2433	) -> Result<Option<WebBootRelease>, String> {
  2434	    let (_, process_backend) = backend
  2435	        .host()
  2436	        .ok_or_else(|| "desktop backend is not ready".to_owned())?;
  2437	    let process = process_backend
  2438	        .process()
  2439	        .ok_or_else(|| "desktop host process is not ready".to_owned())?;
  2440	    let mut ready_receiver = process.ready_receiver();
  2441	    let ready = ready_receiver
  2442	        .wait_for(Option::is_some)
  2443	        .await
  2444	        .map_err(|_| "desktop host readiness channel closed".to_owned())?
  2445	        .clone()
  2446	        .expect("ready receiver settled")
  2447	        .map_err(|error| error.to_string())?;
  2448	    let url = format!("{}/", ready.url.trim_end_matches('/'));
  2449	    let response = reqwest::Client::new()
  2450	        .get(url)
  2451	        .header(reqwest::header::COOKIE, ready.authentication_cookie)
  2452	        .send()
  2453	        .await
  2454	        .map_err(|error| format!("host boot probe transport failure: {error}"))?;
  2455	    if !response.status().is_success() {
  2456	        return Err(format!(
  2457	            "host boot probe transport failure: HTTP {}",
  2458	            response.status()
  2459	        ));
  2460	    }
  2461	    let bytes = response
  2462	        .bytes()
  2463	        .await
  2464	        .map_err(|error| format!("host boot probe read failure: {error}"))?;
  2465	    let bounded = &bytes[..bytes.len().min(BOOT_PROBE_BUDGET)];
  2466	    let html = String::from_utf8_lossy(bounded);
  2467	    Ok(host_release_from_index_html(&html))
  2468	}
  2469	
  2470	async fn host_rpc(
  2471	    backend: &Arc<BackendController<ProcessBackend>>,
  2472	    method: &str,
  2473	    args: Vec<Value>,
  2474	) -> Result<Value, String> {
  2475	    host_rpc_typed(backend, method, args)
  2476	        .await
  2477	        .map_err(|error| error.describe())
  2478	}
  2479	
  2480	/// Invoke a generated Remote endpoint with its required plain-object argument map.
  2481	/// Positional arrays are retained only for legacy non-settings compatibility callers.
  2482	async fn host_rpc_named(
  2483	    backend: &Arc<BackendController<ProcessBackend>>,
  2484	    method: &str,
  2485	    args: Value,
  2486	) -> Result<Value, String> {
  2487	    host_rpc_named_typed(backend, method, args)
  2488	        .await
  2489	        .map_err(|error| error.message)
  2490	}
  2491	
  2492	async fn host_ready_metadata(
  2493	    backend: &Arc<BackendController<ProcessBackend>>,
  2494	) -> Result<(String, String), HostRpcError> {
  2495	    // Startup races the supervised Host child: the shell issues its first
  2496	    // reads before the backend reaches Ready, and an instant failure here was
  2497	    // the red Disconnected indicator that only a manual reconnect cleared.
  2498	    // Await the attempt for a bounded window instead of failing the first
  2499	    // call of every cold launch.
  2500	    let mut attempts = 0_u32;
  2501	    let (_, process_backend) = loop {
  2502	        if let Some(host) = backend.host() {
  2503	            break host;
  2504	        }
  2505	        attempts += 1;
  2506	        if attempts > 300 {
  2507	            return Err(HostRpcError::transport("desktop backend is not ready"));
  2508	        }
  2509	        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
  2510	    };
  2511	    let process = process_backend
  2512	        .process()
  2513	        .ok_or_else(|| HostRpcError::transport("desktop host process is not ready"))?;
  2514	    let mut ready_receiver = process.ready_receiver();
  2515	    let ready = ready_receiver
  2516	        .wait_for(Option::is_some)
  2517	        .await
  2518	        .map_err(|_| HostRpcError::transport("desktop host readiness channel closed"))?
  2519	        .clone()
  2520	        .expect("ready receiver settled")
  2521	        .map_err(|error| HostRpcError::transport(error.to_string()))?;
  2522	    Ok((ready.url, ready.authentication_cookie))
  2523	}
  2524	
  2525	/// Project the shell's legacy positional calls onto the exact named Typert
  2526	/// argument object. The gateway rejects arrays outright; an unknown non-empty
  2527	/// positional call therefore fails before transport instead of becoming a
  2528	/// malformed request.
  2529	fn positional_rpc_args(method: &str, args: Vec<Value>) -> Result<Value, HostRpcError> {
  2530	    fn named(
  2531	        method: &str,
  2532	        args: Vec<Value>,
  2533	        names: &'static [&'static str],
  2534	    ) -> Result<Value, HostRpcError> {
  2535	        if args.len() > names.len() {
  2536	            return Err(HostRpcError::transport(format!(
  2537	                "invalid positional call for {method}: expected at most {} argument(s), got {}",
  2538	                names.len(),
  2539	                args.len()
  2540	            )));
  2541	        }
  2542	        let object = names
  2543	            .iter()
  2544	            .copied()
  2545	            .zip(args)
  2546	            .map(|(name, value)| (name.to_owned(), value))
  2547	            .collect::<serde_json::Map<_, _>>();
  2548	        Ok(Value::Object(object))
  2549	    }
  2550	
  2551	    match method {
  2552	        "settings/describe"
  2553	        | "settings/openSettingsDocument"
  2554	        | "llm/listProviders"
  2555	        | "llm/listConfigurableProviders"
  2556	        | "session/modelCatalog"
  2557	        | "agentPresets/list"
  2558	        | "pluginManager/listBundles"
  2559	        | "permissionPresets/catalog" => {
  2560	            if args.is_empty() {
  2561	                Ok(json!({}))
  2562	            } else {
  2563	                Err(HostRpcError::transport(format!(
  2564	                    "invalid positional call for {method}: expected 0 argument(s), got {}",
  2565	                    args.len()
  2566	                )))
  2567	            }
  2568	        }
  2569	        "settings/mutate" => named(method, args, &["ns", "ops", "expectedRevision"]),
  2570	        "settings/update" => named(method, args, &["ns", "patch", "expectedRevision"]),
  2571	        "settings/replace" => named(method, args, &["ns", "section", "expectedRevision"]),
  2572	        "credentials/describe" => named(method, args, &["refs"]),
  2573	        "credentials/set" => named(method, args, &["ref", "value"]),
  2574	        "credentials/unset" => named(method, args, &["ref"]),
  2575	        "llm/discoverModels" => named(method, args, &["settingsNs", "request"]),
  2576	        "productAnalytics/report" => named(method, args, &["event"]),
  2577	        "permissionPresets/set" => named(method, args, &["request"]),
  2578	        _ if args.is_empty() => Ok(json!({})),
  2579	        _ => Err(HostRpcError::transport(format!(
  2580	            "invalid positional call for {method}: no wire-name projection is registered"
  2581	        ))),
  2582	    }
  2583	}
  2584	
  2585	pub(crate) async fn host_rpc_typed(
  2586	    backend: &Arc<BackendController<ProcessBackend>>,
  2587	    method: &str,
  2588	    args: Vec<Value>,
  2589	) -> Result<Value, HostRpcError> {
  2590	    let args = positional_rpc_args(method, args)?;
  2591	    host_rpc_args_typed(backend, method, args).await
  2592	}
  2593	
  2594	/// Generated Typert unary call with its exact named-argument object.
  2595	pub(crate) async fn host_rpc_named_typed(
  2596	    backend: &Arc<BackendController<ProcessBackend>>,
  2597	    method: &str,
  2598	    args: Value,
  2599	) -> Result<Value, HostRpcError> {
  2600	    host_rpc_args_typed(backend, method, args).await
  2601	}
  2602	
  2603	async fn host_rpc_args_typed(
  2604	    backend: &Arc<BackendController<ProcessBackend>>,
  2605	    method: &str,
  2606	    args: Value,
  2607	) -> Result<Value, HostRpcError> {
  2608	    let (base_url, authentication_cookie) = host_ready_metadata(backend).await?;
  2609	    let url = format!(
  2610	        "{}/api/{method}",
  2611	        base_url.trim_end_matches('/'),
  2612	        method = method
  2613	    );
  2614	    let body = json!({
  2615	        "type": "client-request",
  2616	        "rpcId": uuid::Uuid::new_v4().to_string(),
  2617	        "method": method,
  2618	        "payload": { "args": args },
  2619	    });
  2620	    let response = reqwest::Client::new()
  2621	        .post(url)
  2622	        .header(reqwest::header::COOKIE, authentication_cookie)
  2623	        .header(reqwest::header::CONTENT_TYPE, "application/json")
  2624	        .json(&body)
  2625	        .send()
  2626	        .await
  2627	        .map_err(|error| {
  2628	            HostRpcError::transport(format!("transport failure for {method}: {error}"))
  2629	        })?;
  2630	    if !response.status().is_success() {
  2631	        // Receiving any HTTP response proves the Host connection exists. Endpoint
  2632	        // absence or gateway failure is a bounded surface error, not a dropped
  2633	        // backend connection.
  2634	        return Err(HostRpcError {
  2635	            code: "gateway/http".into(),
  2636	            message: format!(
  2637	                "Host endpoint {method} failed with HTTP {}",
  2638	                response.status()
  2639	            ),
  2640	            details: json!({ "status": response.status().as_u16() }),
  2641	        });
  2642	    }
  2643	    let envelope: Value = response.json().await.map_err(|error| {
  2644	        HostRpcError::transport(format!("invalid response for {method}: {error}"))
  2645	    })?;
  2646	    let result = envelope.get("result").ok_or_else(|| {
  2647	        HostRpcError::transport(format!("invalid response for {method}: missing result"))
  2648	    })?;
  2649	    if result.get("ok").and_then(Value::as_bool) == Some(true) {
  2650	        Ok(result.get("value").cloned().unwrap_or(Value::Null))
  2651	    } else {
  2652	        let error = result.get("error").cloned().unwrap_or_else(|| json!({}));
  2653	        Err(HostRpcError {
  2654	            code: error
  2655	                .get("code")
  2656	                .and_then(Value::as_str)
  2657	                .unwrap_or("gateway/internal")
  2658	                .to_owned(),
  2659	            message: error
  2660	                .get("message")
  2661	                .and_then(Value::as_str)
  2662	                .unwrap_or("remote call failed")
  2663	                .to_owned(),
  2664	            details: error.get("details").cloned().unwrap_or_else(|| json!({})),
  2665	        })
  2666	    }
  2667	}
  2668	
  2669	#[derive(Default)]
  2670	struct DesktopCarrierSlots {
  2671	    channel: Option<DesktopChannelState>,
  2672	    update: Option<DesktopUpdatePresentation>,
  2673	}
  2674	
  2675	type DesktopUpdateListener = Box<dyn Fn(DesktopUpdatePresentation) + 'static>;
  2676	type DesktopOpenAction = Rc<dyn Fn() -> futures::future::LocalBoxFuture<'static, bool> + 'static>;
  2677	
  2678	/// Shell-owned carrier fanout. It stores only the newest fixed-size update
  2679	/// presentation; listener ownership is bounded by live Desktop windows and
  2680	/// released through the subscription disposer.
  2681	struct ShellDesktopUpdateBridge {
  2682	    channels: Option<Rc<dyn DesktopChannelBridge>>,
  2683	    presentation: RefCell<DesktopUpdatePresentation>,
  2684	    listeners: Rc<RefCell<Vec<(u64, DesktopUpdateListener)>>>,
  2685	    next_listener: Cell<u64>,
  2686	    open_action: DesktopOpenAction,
  2687	}
  2688	
  2689	impl ShellDesktopUpdateBridge {
  2690	    fn new(
  2691	        channels: Option<Rc<dyn DesktopChannelBridge>>,
  2692	        initial: DesktopUpdatePresentation,
  2693	        open_action: DesktopOpenAction,
  2694	    ) -> Self {
  2695	        Self {
  2696	            channels,
  2697	            presentation: RefCell::new(initial),
  2698	            listeners: Rc::new(RefCell::new(Vec::new())),
  2699	            next_listener: Cell::new(0),
  2700	            open_action,
  2701	        }
  2702	    }
  2703	
  2704	    fn publish(&self, presentation: DesktopUpdatePresentation) {
  2705	        *self.presentation.borrow_mut() = presentation.clone();
  2706	        for (_, listener) in self.listeners.borrow().iter() {
  2707	            listener(presentation.clone());
  2708	        }
  2709	    }
  2710	
  2711	    fn publish_channel_configuration(&self, channel: &DesktopChannelState) {
  2712	        let mut presentation = self.presentation.borrow().clone();
  2713	        presentation.configuration_error = channel.error;
  2714	        self.publish(presentation);
  2715	    }
  2716	
  2717	    fn open_result(&self) -> futures::future::LocalBoxFuture<'static, bool> {
  2718	        (self.open_action)()
  2719	    }
  2720	}
  2721	
  2722	impl DesktopUpdateBridge for ShellDesktopUpdateBridge {
  2723	    fn channels(&self) -> Option<Rc<dyn DesktopChannelBridge>> {
  2724	        self.channels.clone()
  2725	    }
  2726	
  2727	    fn status(&self) -> BridgeReply<DesktopUpdatePresentation> {
  2728	        let presentation = self.presentation.borrow().clone();
  2729	        Box::pin(async move { presentation })
  2730	    }
  2731	
  2732	    fn open(&self) -> BridgeReply<()> {
  2733	        let open = self.open_result();
  2734	        Box::pin(async move {
  2735	            let _ = open.await;
  2736	        })
  2737	    }
  2738	
  2739	    fn subscribe(&self, listener: DesktopUpdateListener) -> Unsubscribe {
  2740	        let id = self.next_listener.get().saturating_add(1);
  2741	        self.next_listener.set(id);
  2742	        self.listeners.borrow_mut().push((id, listener));
  2743	        let listeners = self.listeners.clone();
  2744	        Box::new(move || {
  2745	            listeners
  2746	                .borrow_mut()
  2747	                .retain(|(candidate, _)| *candidate != id);
  2748	        })
  2749	    }
  2750	}
  2751	
  2752	struct DesktopCarrierSubscriptions {
  2753	    channel: Option<Unsubscribe>,
  2754	    update: Option<Unsubscribe>,
  2755	}
  2756	
  2757	impl Drop for DesktopCarrierSubscriptions {
  2758	    fn drop(&mut self) {
  2759	        if let Some(unsubscribe) = self.channel.take() {
  2760	            unsubscribe();
  2761	        }
  2762	        if let Some(unsubscribe) = self.update.take() {
  2763	            unsubscribe();
  2764	        }
  2765	    }
  2766	}
  2767	
  2768	struct FileOperationState {
  2769	    kind: FileOperationKind,
  2770	    target: String,
  2771	    draft: String,
  2772	}
  2773	
  2774	#[derive(Clone, Debug, PartialEq)]
  2775	struct FileContextMenuState {
  2776	    path: String,
  2777	    directory: bool,
  2778	    x: f32,
  2779	    y: f32,
  2780	}
  2781	
  2782	enum SettingsOnboardingMount {
  2783	    Welcome {
  2784	        entity: Entity<WelcomeNotice>,
  2785	    },
  2786	    DeepSeek {
  2787	        entity: Entity<DeepSeekOnboardingDialog>,
  2788	        _subscription: Subscription,
  2789	    },
  2790	}
  2791	
  2792	impl SettingsOnboardingMount {
  2793	    fn id(&self) -> &'static str {
  2794	        match self {
  2795	            Self::Welcome { .. } => "welcome-notice",
  2796	            Self::DeepSeek { .. } => "deepseek-official",
  2797	        }
  2798	    }
  2799	}
  2800	
  2801	/// One ordered onboarding persistence write. `patch` merges into the
  2802	/// `ui-settings-account` progress; `preferences` carries the active chat and
  2803	/// developer-tool values a completion must persist before its done marker,
  2804	/// mirroring the oracle `onboarding-state.ts` serialized write pipeline.
  2805	struct OnboardingWrite {
  2806	    patch: Value,
  2807	    preferences: Option<(String, String, bool)>,
  2808	}
  2809	
  2810	struct AccountSignInChoice {
  2811	    account: Entity<AccountUi>,
  2812	}
  2813	
  2814	impl Render for AccountSignInChoice {
  2815	    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
  2816	        self.account
  2817	            .update(cx, |ui, cx| ui.render_shell_overlay(window, cx))
  2818	    }
  2819	}
  2820	
  2821	type WelcomeListener = Arc<dyn Fn() + Send + Sync>;
  2822	
  2823	#[derive(Default)]
  2824	struct NativeWelcomeScopeInner {
  2825	    snapshot: Option<WelcomeScopeSnapshot>,
  2826	    revision: Option<u64>,
  2827	    listeners: BTreeMap<u64, WelcomeListener>,
  2828	    next_listener: u64,
  2829	}
  2830	
  2831	/// Thread-safe native owner of the oracle `configForms.get("ui-settings-general")`
  2832	/// scope. It revision-fences writes, folds successful namespace views into its
  2833	/// held snapshot, and awaits a recovery describe before settling a refusal.
  2834	#[derive(Clone)]
  2835	struct NativeWelcomeSettingsScope {
  2836	    bridge: HostBridge,
  2837	    events: mpsc::Sender<HostEvent>,
  2838	    inner: Arc<std::sync::Mutex<NativeWelcomeScopeInner>>,
  2839	}
  2840	
  2841	impl NativeWelcomeSettingsScope {
  2842	    fn new(bridge: HostBridge, events: mpsc::Sender<HostEvent>) -> Arc<Self> {
  2843	        let scope = Arc::new(Self {
  2844	            bridge,
  2845	            events,
  2846	            inner: Arc::new(std::sync::Mutex::new(NativeWelcomeScopeInner {
  2847	                snapshot: Some(WelcomeScopeSnapshot::Loading),
  2848	                ..NativeWelcomeScopeInner::default()
  2849	            })),
  2850	        });
  2851	        scope.refresh();
  2852	        scope
  2853	    }
  2854	
  2855	    async fn rpc(
  2856	        bridge: &HostBridge,
  2857	        method: &'static str,
  2858	        args: Value,
  2859	    ) -> Result<Value, HostRpcError> {
  2860	        let Some(backend) = bridge.backend.clone() else {
  2861	            return Err(HostRpcError::transport("desktop backend is unavailable"));
  2862	        };
  2863	        bridge
  2864	            .runtime
  2865	            .spawn(async move { host_rpc_named_typed(&backend, method, args).await })
  2866	            .await
  2867	            .map_err(|error| HostRpcError::transport(format!("Host task failed: {error}")))?
  2868	    }
  2869	
  2870	    fn publish(&self, snapshot: WelcomeScopeSnapshot, revision: Option<u64>) {
  2871	        let listeners = {
  2872	            let mut inner = self.inner.lock().unwrap();
  2873	            inner.snapshot = Some(snapshot);
  2874	            inner.revision = revision;
  2875	            inner.listeners.values().cloned().collect::<Vec<_>>()
  2876	        };
  2877	        for listener in listeners {
  2878	            listener();
  2879	        }
  2880	    }
  2881	
  2882	    fn apply_describe(&self, result: Result<Value, HostRpcError>) {
  2883	        let row = result.ok().and_then(|describe| {
  2884	            if !HarnessShell::wire_json_allowed(&describe) {
  2885	                return None;
  2886	            }
  2887	            describe
  2888	                .get("namespaces")
  2889	                .and_then(Value::as_array)
  2890	                .and_then(|namespaces| {
  2891	                    namespaces.iter().find(|row| {
  2892	                        row.get("ns").and_then(Value::as_str)
  2893	                            == Some(WELCOME_NOTICE_SETTINGS_NAMESPACE)
  2894	                    })
  2895	                })
  2896	                .cloned()
  2897	        });
  2898	        if let Some(row) = row {
  2899	            let value = row.get("value").cloned().unwrap_or_else(|| json!({}));
  2900	            let revision = row.get("revision").and_then(Value::as_u64);
  2901	            self.publish(WelcomeScopeSnapshot::Ready(Some(value)), revision);
  2902	        } else {
  2903	            self.publish(WelcomeScopeSnapshot::Unavailable, None);
  2904	        }
  2905	    }
  2906	
  2907	    fn refresh(&self) {
  2908	        if self.bridge.backend.is_none() {
  2909	            self.publish(WelcomeScopeSnapshot::Unavailable, None);
  2910	            return;
  2911	        }
  2912	        let scope = self.clone();
  2913	        self.bridge.runtime.spawn(async move {
  2914	            let result = Self::rpc(&scope.bridge, "settings/describe", json!({})).await;
  2915	            scope.apply_describe(result);
  2916	        });
  2917	    }
  2918	}
  2919	
  2920	#[async_trait]
  2921	impl WelcomeSettingsScope for NativeWelcomeSettingsScope {
  2922	    fn snapshot(&self) -> WelcomeScopeSnapshot {
  2923	        self.inner
  2924	            .lock()
  2925	            .unwrap()
  2926	            .snapshot
  2927	            .clone()
  2928	            .unwrap_or(WelcomeScopeSnapshot::Loading)
  2929	    }
  2930	
  2931	    fn subscribe(&self, listener: Arc<dyn Fn() + Send + Sync>) -> models_join::Subscription {
  2932	        let mut inner = self.inner.lock().unwrap();
  2933	        let id = inner.next_listener;
  2934	        inner.next_listener = inner.next_listener.saturating_add(1);
  2935	        inner.listeners.insert(id, listener);
  2936	        let inner = self.inner.clone();
  2937	        models_join::Subscription::new(move || {
  2938	            if let Ok(mut inner) = inner.lock() {
  2939	                inner.listeners.remove(&id);
  2940	            }
  2941	        })
  2942	    }
  2943	
  2944	    async fn set(&self, field: &str, value: &str) -> anyhow::Result<()> {
  2945	        let revision = self.inner.lock().unwrap().revision;
  2946	        let ops = json!([{ "op": "set", "path": [field], "value": value }]);
  2947	        let args = settings_mutate_args(WELCOME_NOTICE_SETTINGS_NAMESPACE, ops, revision);
  2948	        let result = Self::rpc(&self.bridge, "settings/mutate", args).await;
  2949	        let result_view = result.ok();
  2950	        let accepted = result_view.as_ref().and_then(|view| {
  2951	            if !HarnessShell::wire_json_allowed(view)
  2952	                || view.get("ns").and_then(Value::as_str) != Some(WELCOME_NOTICE_SETTINGS_NAMESPACE)
  2953	            {
  2954	                return None;
  2955	            }
  2956	            let section = view.get("value").cloned().unwrap_or_else(|| json!({}));
  2957	            let revision = view.get("revision").and_then(Value::as_u64);
  2958	            Some((section, revision))
  2959	        });
  2960	        if let Some((section, revision)) = accepted {
  2961	            if let Some(view) = result_view {
  2962	                let _ = self.events.send(HostEvent {
  2963	                    method: "settings/mutate",
  2964	                    result: Ok(view),
  2965	                });
  2966	            }
  2967	            self.publish(WelcomeScopeSnapshot::Ready(Some(section)), revision);
  2968	            return Ok(());
  2969	        }
  2970	
  2971	        // A conflict is expected concurrent-write state. Even for transport or
  2972	        // malformed-result failures, settle only after the same recovery read so
  2973	        // the notice never claims acknowledgement from an unobserved write.
  2974	        let recovery = Self::rpc(&self.bridge, "settings/describe", json!({})).await;
  2975	        if let Ok(describe) = &recovery {
  2976	            let _ = self.events.send(HostEvent {
  2977	                method: "settings/describe",
  2978	                result: Ok(describe.clone()),
  2979	            });
  2980	        }
  2981	        self.apply_describe(recovery);
  2982	        Ok(())
  2983	    }
  2984	}
  2985	
  2986	struct NativeCredentialOnboardingHost {
  2987	    bridge: HostBridge,
  2988	    store: Arc<ModelsSettingsStore>,
  2989	    account: Entity<AccountUi>,
  2990	    use_api_key: Rc<RefCell<Option<Rc<dyn Fn(&mut Window, &mut App)>>>>,
  2991	}
  2992	
  2993	impl CredentialOnboardingHost for NativeCredentialOnboardingHost {
  2994	    fn reload_models(&self) {
  2995	        let load = self.store.load();
  2996	        self.bridge.runtime.spawn(async move {
  2997	            load.refresh.await;
  2998	            let _ = load.completion.await;
  2999	        });
  3000	    }
  3001	
  3002	    fn store_credential(
  3003	        &self,
  3004	        reference: String,
  3005	        value: String,
  3006	    ) -> ModelsReply<Result<(), String>> {
  3007	        let bridge = self.bridge.clone();
  3008	        Box::pin(async move {
  3009	            bridge
  3010	                .rpc_local_object(
  3011	                    "credentials/set",
  3012	                    json!({ "ref": reference, "value": value }),
  3013	                )
  3014	                .await
  3015	                .map(|_| ())
  3016	                .map_err(|error| error.message)
  3017	        })
  3018	    }
  3019	
  3020	    fn remove_credential(&self, reference: String) -> ModelsReply<Result<(), String>> {
  3021	        let bridge = self.bridge.clone();
  3022	        Box::pin(async move {
  3023	            bridge
  3024	                .rpc_local_object("credentials/unset", json!({ "ref": reference }))
  3025	                .await
  3026	                .map(|_| ())
  3027	                .map_err(|error| error.message)
  3028	        })
  3029	    }
  3030	
  3031	    fn api_key_save_click(&self) {}
  3032	
  3033	    fn sign_in_choice(
  3034	        &self,
  3035	        _complete: Rc<dyn Fn(&mut App)>,
  3036	        use_api_key: Rc<dyn Fn(&mut Window, &mut App)>,
  3037	        _window: &mut Window,
  3038	        cx: &mut App,
  3039	    ) -> Option<gpui::AnyView> {
  3040	        *self.use_api_key.borrow_mut() = Some(use_api_key);
  3041	        let account = self.account.clone();
  3042	        Some(
  3043	            cx.new(move |_| AccountSignInChoice {
  3044	                account: account.clone(),
  3045	            })
  3046	            .into(),
  3047	        )
  3048	    }
  3049	}
  3050	
  3051	/// Owner-retained focus identity for the sidebar More menu. Handles live for
  3052	/// the shell and the entry map is retained only for currently registered panels,
  3053	/// so pin/unpin churn cannot accumulate stale focus objects.
  3054	struct SidebarMoreFocus {
  3055	    anchor: FocusHandle,
  3056	    browse: FocusHandle,
  3057	    create: FocusHandle,
  3058	    entries: HashMap<String, EntryFocusHandles>,
  3059	}
  3060	
  3061	/// Native occupant identity for the `sidebar.panellist.actions` list slot.
  3062	/// The bundled native shell statically mounts entry customization, mirroring
  3063	/// the web bundle patch; keeping the registration list explicit makes
  3064	/// `has_entry_actions` a reflection of composition rather than a constant.
  3065	#[derive(Clone, Copy, Debug, PartialEq, Eq)]
  3066	enum SidebarPanelActionsOccupant {
  3067	    EntryCustomization,
  3068	}
  3069	const MANUAL_FILE_WORKSPACE_KEY: &str = "manual";
  3070	const UNRESOLVED_FILE_WORKSPACE_KEY: &str = "unresolved";
  3071	
  3072	#[derive(Clone, Debug)]
  3073	struct RightFloatDrag {
  3074	    pane_id: String,
  3075	    origin_x: f32,
  3076	    origin_y: f32,
  3077	    x: f32,
  3078	    y: f32,
  3079	    width: f32,
  3080	    height: f32,
  3081	    resize: bool,
  3082	}
  3083	
  3084	#[derive(Clone, Debug)]
  3085	struct RightTabDrag {
  3086	    key: String,
  3087	    pane_id: String,
  3088	    origin_x: f32,
  3089	    origin_y: f32,
  3090	    x: f32,
  3091	    y: f32,
  3092	}
  3093	
  3094	struct HarnessShell {
  3095	    sidebar_open: bool,
  3096	    sidebar_state: SidebarState,
  3097	    sidebar_panels: Vec<SidebarPanelMetadata>,
  3098	    sidebar_panel_actions: Vec<SidebarPanelActionsOccupant>,
  3099	    sidebar_more_focus: SidebarMoreFocus,
  3100	    sidebar_dispatch: sidebar_shell::Dispatch,
  3101	    settings_state: SettingsShellState,
  3102	    settings_document: SettingsDocumentState,
  3103	    settings_desktop_update: DesktopUpdateView,
  3104	    settings_desktop_channel: DesktopChannelSource,
  3105	    desktop_channel_bridge: Rc<DesktopChannelFileBridge>,
  3106	    desktop_update_bridge: Rc<ShellDesktopUpdateBridge>,
  3107	    desktop_channel_menu_open: bool,
  3108	    desktop_channel_notice_timer: Option<u64>,
  3109	    desktop_update_source: DesktopUpdateSource,
  3110	    desktop_carrier_subscriptions: DesktopCarrierSubscriptions,
  3111	    settings_nav_scroll: ScrollHandle,
  3112	    settings_options_scroll: ScrollHandle,
  3113	    settings_dispatch: settings_shell::Dispatch,
  3114	    settings_onboarding_registry: settings_shell::SettingsOnboardingRegistry,
  3115	    onboarding_mount: Option<SettingsOnboardingMount>,
  3116	    onboarding_use_api_key: Rc<RefCell<Option<Rc<dyn Fn(&mut Window, &mut App)>>>>,
  3117	    onboarding_api_key_requested: bool,
  3118	    onboarding_write_active: Option<OnboardingWrite>,
  3119	    onboarding_write_queue: std::collections::VecDeque<OnboardingWrite>,
  3120	    onboarding_write_failed: Option<OnboardingWrite>,
  3121	    settings_sections: settings_composition::SettingsSectionRegistry,
  3122	    _settings_section_registrations: Vec<settings_composition::SettingsSectionRegistration>,
  3123	    settings_panel_focus: SettingsPanelFocus,
  3124	    settings_trigger_focus: FocusHandle,
  3125	    settings_previous_focus: Option<FocusHandle>,
  3126	    settings_focus_pending: bool,
  3127	    host_bridge: HostBridge,
  3128	    host_events: mpsc::Sender<HostEvent>,
  3129	    host_release_tracker: HostReleaseTracker,
  3130	    settings_values: BTreeMap<String, Value>,
  3131	    welcome_settings_revision: Arc<AtomicU64>,
  3132	    settings_served: BTreeSet<String>,
  3133	    settings_loading: bool,
  3134	    settings_describe_rerun: bool,
  3135	    settings_describe_generation: u64,
  3136	    settings_writable: bool,
  3137	    settings_error: Option<String>,
  3138	    language_menu_open: bool,
  3139	    theme_runtime: Arc<ThemeRuntime>,
  3140	    appearance_row: Entity<ThemeAppearanceRow>,
  3141	    font_settings_group: Entity<FontSettingsGroup>,
  3142	    transcript_settings: Entity<TranscriptViewRowView>,
  3143	    enter_behavior_row: Entity<EnterBehaviorRow>,
  3144	    theme_snapshot: ThemeSnapshot,
  3145	    default_text_family: String,
  3146	    default_code_family: String,
  3147	    settings_descriptor_ready: bool,
  3148	    permission_directory: PermissionDirectory<String>,
  3149	    permission_connection_generation: u64,
  3150	    permission_picker: Entity<PermissionPicker>,
  3151	    permission_session_picker: Entity<PermissionPicker>,
  3152	    permission_error: Option<String>,
  3153	    permission_descriptor_error: Option<String>,
  3154	    permission_refresh_after_pending: bool,
  3155	    permission_invalidation_pending: Arc<AtomicBool>,
  3156	    settings_invalidation_pending: Arc<AtomicBool>,
  3157	    models_store: Arc<ModelsSettingsStore>,
  3158	    settings_account_section: Option<SettingsSectionRegistration>,
  3159	    _browser_settings_report: BrowserActivationReport,
  3160	    account_watch: Option<remote::NativeAccountWatch>,
  3161	    notification_client: NotificationClient,
  3162	    notice_stack: Entity<NoticeStack>,
  3163	    _notice_store_subscription: NoticeSubscription,
  3164	    account_state: Option<Value>,
  3165	    account_profile: Option<AccountQuery<AccountProfileUi>>,
  3166	    account_balance: Option<AccountQuery<AccountBalanceUi>>,
  3167	    account_stream_failed: bool,
  3168	    account_generation: u64,
  3169	    account_detail_generations: HashMap<&'static str, u64>,
  3170	    account_opened_attempt: Option<String>,
  3171	    account_returned_attempt: Option<String>,
  3172	    account_requests: HashMap<&'static str, u64>,
  3173	    agent_preset_section_controller: AgentPresetSectionController,
  3174	    agent_preset_section: Entity<AgentPresetSectionView>,
  3175	    agent_preset_seat_controller: AgentPresetSeatController,
  3176	    agent_preset_seat: Entity<AgentPresetSeatView>,
  3177	    agent_preset_roster_controller: AgentPresetSettingsController,
  3178	    agent_preset_stage: SharedStage,
  3179	    agent_preset_current_session: Rc<RefCell<Option<SeatSession>>>,
  3180	    agent_preset_developer_tools: AgentPresetSnapshotStore<bool>,
  3181	    agent_preset_form: AgentPresetSnapshotStore<PresetFormSnapshot>,
  3182	    agent_preset_reconcile_requested: Rc<Cell<u64>>,
  3183	    agent_preset_reconcile_running: Rc<Cell<bool>>,
  3184	    _agent_preset_section_observation:
  3185	        dsh_client_ui_agent_preset::units::u154b::gpui_bind::StoreObservation,
  3186	    _agent_preset_seat_observation:
  3187	        dsh_client_ui_agent_preset::units::u154b::gpui_bind::StoreObservation,
  3188	    _agent_preset_roster_observation:
  3189	        dsh_client_ui_agent_preset::units::u154b::gpui_bind::StoreObservation,
  3190	    models_section: Entity<NativeModelsSection>,
  3191	    account_ui: Entity<AccountUi>,
  3192	    agent_presets: Option<Value>,
  3193	    plugin_manager_surface: Entity<plugin_manager::PluginManagerSurface>,
  3194	    plugin_bundles: Option<Value>,
  3195	    remote_connection_probe_started: bool,
  3196	    remote_connection_available: bool,
  3197	    remote_connection: Option<Arc<RemoteConnectionComposition>>,
  3198	    remote_connection_pairing: Arc<std::sync::Mutex<Option<RemoteOutcome<PairingRequestsValue>>>>,
  3199	    remote_connection_pairing_task: Option<tokio::task::JoinHandle<()>>,
  3200	    remote_connection_clipboard_sender: ClipboardWriteSender,
  3201	    remote_connection_clipboard_receiver: ClipboardWriteReceiver,
  3202	    _remote_connection_unsubscribers: Vec<Box<dyn Fn() + Send + Sync>>,
  3203	    connection_indicator: Option<ConnectionIndicatorState>,
  3204	    developer_tools: bool,
  3205	    session_log_upload: bool,
  3206	    action_cards_enabled: bool,
  3207	    sidebar_width: f32,
  3208	    sidebar_drag: Option<(f32, f32)>,
  3209	    right_split_drag: Option<(f32, f32)>,
  3210	    right_float_drag: Option<RightFloatDrag>,
  3211	    right_tab_drag: Option<RightTabDrag>,
  3212	    right_strip_scrolls: HashMap<String, ScrollHandle>,
  3213	    last_viewport: f32,
  3214	    composer: Entity<InputBar>,
  3215	    composer_placeholder_mode: ComposerPlaceholderMode,
  3216	    composer_submitting: bool,
  3217	    composer_submit_gate: Rc<Cell<bool>>,
  3218	    composer_stats_open: ComposerStatsOpen,
  3219	    composer_stats_mode: PerformanceUsageMode,
  3220	    composer_stats_dispatch: StatsPillDispatch,
  3221	    command_catalog: BTreeMap<String, Vec<NativeCommandDescriptor>>,
  3222	    command_catalog_loading: BTreeSet<String>,
  3223	    skill_catalog: BTreeMap<String, Vec<NativeSkillEntry>>,
  3224	    skill_catalog_loading: BTreeSet<String>,
  3225	    command_menu_candidates: Rc<
  3226	        RefCell<
  3227	            Vec<(
  3228	                NativeCommandDescriptor,
  3229	                dsh_client_ui_input_trigger::units::u141b::TriggerHit,
  3230	            )>,
  3231	        >,
  3232	    >,
  3233	    command_menu_highlight: usize,
  3234	    command_menu_dismissed: Option<(usize, String)>,
  3235	    reference_menu: Rc<RefCell<Option<NativeReferenceMenu>>>,
  3236	    reference_menu_highlight: usize,
  3237	    reference_menu_dismissed: Option<(usize, String)>,
  3238	    reference_menu_drilled: Option<(usize, String)>,
  3239	    reference_menu_generation: u64,
  3240	    context_meter: ContextMeterState,
  3241	    context_meter_dispatch: ContextMeterDispatch,
  3242	    running_clock_active: Cell<bool>,
  3243	    workspace_browser: Entity<WorkspaceBrowser>,
  3244	    workspace_picker: Option<Entity<WorkspacePicker>>,
  3245	    workspace_picker_subscription: Option<Subscription>,
  3246	    workspace_picker_open: bool,
  3247	    pending_workspace_id: Option<String>,
  3248	    hero_dispatch: Rc<dyn Fn(HeroGesture, &mut Window, &mut App)>,
  3249	    right_sidebar: Entity<SidebarRightView>,
  3250	    workspace_snapshot: BrowserSnapshot,
  3251	    workspace_view_store: WorkspaceViewStore,
  3252	    workspace_dirty: bool,
  3253	    workspace_notice: Option<String>,
  3254	    workspace_notice_generation: u64,
  3255	    workspace_notice_timer: Option<Task<()>>,
  3256	    session_rename_dialog: Entity<SessionRenameView>,
  3257	    workspace_dialogs: Entity<WorkspaceDialogsView>,
  3258	    archive_confirm_dialog: Entity<SessionArchiveConfirmView>,
  3259	    workspace_toast: Entity<WorkspaceToastView>,
  3260	    workspace_toast_seq: u64,
  3261	    workspace_search_request: u64,
  3262	    workspace_invalidation_key: usize,
  3263	    workspace_search_cancel: Option<api::CancelToken>,
  3264	    directory_picker: LocalDirectoryPicker,
  3265	    workspace_action_busy: bool,
  3266	    toggle_focus: FocusHandle,
  3267	    new_session_focus: FocusHandle,
  3268	    terminal_focus: FocusHandle,
  3269	    terminal_rename_focus: FocusHandle,
  3270	    terminal_rename: Option<(String, String, String)>,
  3271	    terminal_sidebar: SidebarRightController,
  3272	    terminals: Option<Arc<ClientTerminals>>,
  3273	    terminal_views: HashMap<(String, String), Arc<TerminalView>>,
  3274	    terminal_presentations: HashMap<(String, String), TerminalPresentation>,
  3275	    terminal_layouts: HashMap<String, SidebarRightLayout>,
  3276	    terminal_watches: HashMap<String, TerminalRosterWatch>,
  3277	    terminal_roster_sender: mpsc::Sender<(String, Vec<WebTerminalInfo>)>,
  3278	    terminal_roster_receiver: mpsc::Receiver<(String, Vec<WebTerminalInfo>)>,
  3279	    terminal_agent_controlled: HashMap<String, BTreeSet<String>>,
  3280	    terminal_shells: Vec<HostTerminalShell>,
  3281	    terminal_shells_requested: bool,
  3282	    terminal_shells_generation: u64,
  3283	    terminal_shell_cancellation: Option<TerminalCancelToken>,
  3284	    terminal_shell_menu_open: bool,
  3285	    terminal_selected_shell: Option<String>,
  3286	    terminal_error: Option<String>,
  3287	    terminal_scrolls: HashMap<(String, String), ScrollHandle>,
  3288	    terminal_pump_started: bool,
  3289	    browser_store: SharedBrowserStore,
  3290	    browser_views: HashMap<String, Entity<BrowserTabView>>,
  3291	    right_tab_menu: Option<String>,
  3292	    right_more_menu_open: bool,
  3293	    right_unpinned_guide_entries: BTreeSet<String>,
  3294	    runtime: Entity<ChatRuntime>,
  3295	    usage_open_turns: BTreeSet<u32>,
  3296	    copied_turn: Option<(u32, u64)>,
  3297	    backend_revision: u64,
  3298	    transcript_list: ListState,
  3299	    transcript_limits: ResidencyLimits,
  3300	    compaction_interactions: RefCell<BTreeMap<u64, CompactionInteractionState>>,
  3301	    compaction_cancellations: RefCell<BTreeMap<(u64, u64), CompactionCancellation>>,
  3302	    system_prompt_open_rows: RefCell<BTreeSet<String>>,
  3303	    process_open_rows: RefCell<VecDeque<String>>,
  3304	    skill_rows: BTreeMap<String, Entity<SkillRow>>,
  3305	    sidebar_scroll: ScrollHandle,
  3306	    _central_effects: CentralWorkflowEffects,
  3307	    central_engine: CentralConversationEngine,
  3308	    workflow_panels: HashMap<String, Entity<WorkflowRunPanel>>,
  3309	    session_id: SessionId,
  3310	    pending_navigations: Rc<RefCell<Vec<SubagentAddress>>>,
  3311	    files_open: bool,
  3312	    files_navigator: Entity<FilesNavigatorView>,
  3313	    document_preview: Entity<DocumentPreview>,
  3314	    open_target: Entity<OpenTargetButton>,
  3315	    open_toast: Entity<OpenInAppToast>,
  3316	    open_toast_source: Rc<OpenInAppToastSource>,
  3317	    workspace: Option<Arc<WorkspaceBackend>>,
  3318	    manual_workspace: Result<Arc<WorkspaceBackend>, String>,
  3319	    file_workspace_key: Option<String>,
  3320	    file_workspace_generation: u64,
  3321	    workspace_error: Option<String>,
  3322	    workspace_truncated: bool,
  3323	    workspace_status: Option<String>,
  3324	    base_entries: Vec<WorkspaceEntry>,
  3325	    files_query: String,
  3326	    files_search_excluded_paths: Vec<String>,
  3327	    files_search_include_hidden: bool,
  3328	    files_search_respect_gitignore: bool,
  3329	    loaded_dirs: BTreeSet<String>,
  3330	    scan_generation: u64,
  3331	    scan_in_flight: bool,
  3332	    scan_pending: bool,
  3333	    search_generation: u64,
  3334	    search_in_flight: bool,
  3335	    pending_search: Option<String>,
  3336	    document_generation: u64,
  3337	    document_in_flight: bool,
  3338	    document_poll_in_flight: bool,
  3339	    pending_document_load: bool,
  3340	    selected_file: Option<String>,
  3341	    preview_definitions: Vec<DocumentPreviewDefinition>,
  3342	    active_preview_id: Option<String>,
  3343	    preview_tab: TextTabState,
  3344	    preview_zoom: ZoomPreference,
  3345	    operation: Option<FileOperationState>,
  3346	    operation_focus: FocusHandle,
  3347	    file_context_menu: Option<FileContextMenuState>,
  3348	    open_apps: Vec<String>,
  3349	    open_path_cell: Rc<RefCell<Option<String>>>,
  3350	    open_execute: Execute,
  3351	    open_report: Report,
  3352	    runtime_handle: tokio::runtime::Handle,
  3353	    shortcut_system: shortcuts::ShortcutSystem,
  3354	    shortcut_reference: Entity<ReferenceView>,
  3355	    shortcut_projection: Option<u64>,
  3356	    shortcut_settlements: Vec<(ShortcutWrite, shortcut_ui::SaveResult)>,
  3357	    shortcut_open_requested: bool,
  3358	    shortcut_recording_acknowledge: bool,
  3359	    shortcut_recording_active: bool,
  3360	    shortcut_held: BTreeSet<String>,
  3361	    _shortcut_registry_unsubscribe: Box<dyn Fn() + Send + Sync>,
  3362	    _subscriptions: Vec<Subscription>,
  3363	}
  3364	
  3365	type HarnessSectionRender = for<'cx> fn(
  3366	    &mut HarnessShell,
  3367	    &mut Window,
  3368	    &mut Context<'cx, HarnessShell>,
  3369	) -> gpui::AnyElement;
  3370	
  3371	fn harness_section_factory(render: HarnessSectionRender) -> SettingsSectionFactory {
  3372	    Rc::new(move |host, window, section_cx| {
  3373	        let shell = host
  3374	            .downcast_mut::<HarnessShell>()
  3375	            .expect("settings section factory host is the GPUI shell");
  3376	        let cx = section_cx
  3377	            .downcast_mut::<Context<'static, HarnessShell>>()
  3378	            .expect("settings section factory context is the GPUI shell context");
  3379	        render(shell, window, cx)
  3380	    })
  3381	}
  3382	
  3383	fn localized_section_label(resolve: impl Fn(Locale) -> String + 'static) -> SettingsSectionLabel {
  3384	    SettingsSectionLabel::Localized(Rc::new(resolve))
  3385	}
  3386	
  3387	fn render_general_settings_section(
  3388	    shell: &mut HarnessShell,
  3389	    _: &mut Window,
  3390	    cx: &mut Context<'_, HarnessShell>,
  3391	) -> gpui::AnyElement {
  3392	    shell.general_settings_body(cx).into_any_element()
  3393	}
  3394	
  3395	fn render_models_settings_section(
  3396	    shell: &mut HarnessShell,
  3397	    _: &mut Window,
  3398	    cx: &mut Context<'_, HarnessShell>,
  3399	) -> gpui::AnyElement {
  3400	    shell.models_settings_body(cx).into_any_element()
  3401	}
  3402	
  3403	fn render_plugins_settings_section(
  3404	    shell: &mut HarnessShell,
  3405	    _: &mut Window,
  3406	    cx: &mut Context<'_, HarnessShell>,
  3407	) -> gpui::AnyElement {
  3408	    shell.simple_settings_body("plugins", cx).into_any_element()
  3409	}
  3410	
  3411	/// Oracle desktop-onboarding completion rules (`onboarding-state.ts`
  3412	/// `finish`): an office completion collapses the process, a skip keeps the
  3413	/// standard process, and a development completion keeps the selected process
  3414	/// while switching usage detailed and enabling developer tools.
  3415	fn derive_onboarding_completion(
  3416	    outcome: &str,
  3417	    purpose: Option<&str>,
  3418	    current_process: Option<&str>,
  3419	) -> (String, String, bool) {
  3420	    let office = outcome == "completed" && purpose == Some("office");
  3421	    let development = outcome == "completed" && !office;
  3422	    let process = if office {
  3423	        "compact".to_owned()
  3424	    } else if outcome == "skipped" {
  3425	        "standard".to_owned()
  3426	    } else {
  3427	        current_process
  3428	            .map(str::to_owned)
  3429	            .unwrap_or_else(|| "standard".to_owned())
  3430	    };
  3431	    let usage = if development { "detailed" } else { "compact" }.to_owned();
  3432	    (process, usage, development)
  3433	}
  3434	
  3435	fn render_agent_presets_settings_section(
  3436	    shell: &mut HarnessShell,
  3437	    window: &mut Window,
  3438	    cx: &mut Context<'_, HarnessShell>,
  3439	) -> gpui::AnyElement {
  3440	    let state = HarnessShell::agent_preset_view_state(
  3441	        &shell.agent_preset_section_controller.store().snapshot(),
  3442	    );
  3443	    shell.agent_preset_section.update(cx, |view, cx| {
  3444	        view.update(state, shell.developer_tools, window, cx);
  3445	    });
  3446	    shell.agent_preset_section.clone().into_any_element()
  3447	}
  3448	
  3449	fn render_remote_connection_settings_section(
  3450	    shell: &mut HarnessShell,
  3451	    _: &mut Window,
  3452	    cx: &mut Context<'_, HarnessShell>,
  3453	) -> gpui::AnyElement {
  3454	    shell.remote_connection_settings_body(cx).into_any_element()
  3455	}
  3456	
  3457	fn render_account_settings_section(
  3458	    shell: &mut HarnessShell,
  3459	    window: &mut Window,
  3460	    cx: &mut Context<'_, HarnessShell>,
  3461	) -> gpui::AnyElement {
  3462	    shell
  3463	        .account_ui
  3464	        .update(cx, |ui, cx| ui.render_section(window, cx))
  3465	}
  3466	
  3467	fn register_account_settings_section(
  3468	    registry: &SettingsSectionRegistry,
  3469	) -> SettingsSectionRegistration {
  3470	    registry.register(SettingsSectionContribution::new(
  3471	        "account",
  3472	        -10,
  3473	        localized_section_label(|locale| {
  3474	            account_copy(locale, "nav").unwrap_or("Account").to_owned()
  3475	        }),
  3476	        harness_section_factory(render_account_settings_section),
  3477	    ))
  3478	}
  3479	
  3480	/// Commit the native product assembly's settings sections to the dynamic
  3481	/// ledger. Ordering mirrors the web roster exactly, including the Plugins
  3482	/// navigation entry between Models and Agent Presets; feature pages remain in
  3483	/// their feature-owned renderers behind type-erased factories.
  3484	fn register_product_settings_sections(
  3485	    registry: &SettingsSectionRegistry,
  3486	) -> Vec<SettingsSectionRegistration> {
  3487	    vec![
  3488	        registry.register(SettingsSectionContribution::new(
  3489	            "general",
  3490	            0,
  3491	            localized_section_label(|locale| {
  3492	                settings_shell::copy(locale, "general.nav").to_owned()
  3493	            }),
  3494	            harness_section_factory(render_general_settings_section),
  3495	        )),
  3496	        registry.register(SettingsSectionContribution::new(
  3497	            "models",
  3498	            10,
  3499	            localized_section_label(|locale| ModelsCopy(locale).text("nav")),
  3500	            harness_section_factory(render_models_settings_section),
  3501	        )),
  3502	        registry.register(SettingsSectionContribution::new(
  3503	            "plugins",
  3504	            15,
  3505	            localized_section_label(|locale| plugin_copy(locale.code(), "settingsEntry", &[])),
  3506	            harness_section_factory(render_plugins_settings_section),
  3507	        )),
  3508	        registry.register(SettingsSectionContribution::new(
  3509	            "agent-presets",
  3510	            20,
  3511	            localized_section_label(|locale| AgentPresetCopy::new(locale).t("nav").to_string()),
  3512	            harness_section_factory(render_agent_presets_settings_section),
  3513	        )),
  3514	        registry.register(SettingsSectionContribution::new(
  3515	            "remote-connection",
  3516	            25,
  3517	            localized_section_label(|locale| {
  3518	                remote_connection::remote_connection_copy(locale.code(), "title").to_owned()
  3519	            }),
  3520	            harness_section_factory(render_remote_connection_settings_section),
  3521	        )),
  3522	    ]
  3523	}
  3524	
  3525	fn remote_qr_element(value: &str, dark: gpui::Hsla, light: gpui::Hsla) -> gpui::AnyElement {
  3526	    let modules = qr::encode_qr_modules(value).unwrap_or_default();
  3527	    gpui::canvas(
  3528	        |_, _, _| (),
  3529	        move |bounds, (), window, _| {
  3530	            let size = bounds.size.width.min(bounds.size.height);
  3531	            window.paint_quad(gpui::fill(
  3532	                gpui::Bounds::new(bounds.origin, gpui::size(size, size)),
  3533	                light,
  3534	            ));
  3535	            if modules.is_empty() {
  3536	                return;
  3537	            }
  3538	            let count = modules.len() as f32;
  3539	            let quiet = 4.0;
  3540	            let cell = f32::from(size) / (count + quiet * 2.0);
  3541	            for (row_index, row) in modules.iter().enumerate() {
  3542	                let mut column = 0usize;
  3543	                while column < row.len() {
  3544	                    if !row[column] {
  3545	                        column += 1;
  3546	                        continue;
  3547	                    }
  3548	                    let start = column;
  3549	                    while column < row.len() && row[column] {
  3550	                        column += 1;
  3551	                    }
  3552	                    window.paint_quad(gpui::fill(
  3553	                        gpui::Bounds::new(
  3554	                            gpui::point(
  3555	                                bounds.origin.x + px(cell * (start as f32 + quiet)),
  3556	                                bounds.origin.y + px(cell * (row_index as f32 + quiet)),
  3557	                            ),
  3558	                            gpui::size(px(cell * (column - start) as f32), px(cell)),
  3559	                        ),
  3560	                        dark,
  3561	                    ));
  3562	                }
  3563	            }
  3564	        },
  3565	    )
  3566	    .size(px(240.0))
  3567	    .flex_none()
  3568	    .into_any_element()
  3569	}
  3570	
  3571	impl Drop for HarnessShell {
  3572	    fn drop(&mut self) {
  3573	        self.settings_desktop_channel.dispose();
  3574	        self.desktop_update_source.dispose();
  3575	    }
  3576	}
  3577	
  3578	fn scaled_right_panel_widths(requested: [f32; 3], solved: f32) -> [f32; 3] {
  3579	    let total = requested.iter().sum::<f32>();
  3580	    if solved <= 0.0 || total <= 0.0 {
  3581	        return [0.0; 3];
  3582	    }
  3583	    let scale = solved / total;
  3584	    requested.map(|width| width * scale)
  3585	}
  3586	
  3587	impl HarnessShell {
  3588	    fn new(
  3589	        window: &mut Window,
  3590	        cx: &mut Context<Self>,
  3591	        runtime: Entity<ChatRuntime>,
  3592	        host_bridge: HostBridge,
  3593	    ) -> Self {
  3594	        let runtime_handle = host_bridge.runtime.clone();
  3595	        let (host_events, host_rx) = mpsc::channel();
  3596	        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
  3597	            let system = appearance_from_window(window.appearance());
  3598	            this.theme_runtime.set_system_dark(system.is_dark());
  3599	            cx.update_global::<Theme, _>(|theme, _| theme.set_system_appearance(system));
  3600	            cx.notify();
  3601	        });
  3602	        let composer_submit_gate = Rc::new(Cell::new(true));
  3603	        let initial_placeholder = cx.t(ns::CONVERSATION, "placeholder.hero");
  3604	        let composer = cx.new(|cx| {
  3605	            InputBar::new(
  3606	                InputBarProps {
  3607	                    facts: InputBarFacts {
  3608	                        live_input: true,
  3609	                        live_keyboard: true,
  3610	                        live_actions: true,
  3611	                        owner_placeholder: Some(initial_placeholder.clone()),
  3612	                        uploads_held_text: cx.t(ns::CONVERSATION, "file.stillUploading"),
  3613	                        column_width: 1_000.0,
  3614	                        ..InputBarFacts::default()
  3615	                    },
  3616	                    variant: InputBarVariant::Hero,
  3617	                    language: cx.global::<Catalog>().locale().code().into(),
  3618	                    render_slot: None,
  3619	                },
  3620	                window,
  3621	                cx,
  3622	            )
  3623	        });
  3624	        let composer_focus = composer.read(cx).editor().read(cx).focus_handle(cx);
  3625	        window.focus(&composer_focus);
  3626	        let composer_events = cx.subscribe_in(
  3627	            &composer,
  3628	            window,
  3629	            |this, _input, event, window, cx| match event {
  3630	                InputBarEvent::DraftChanged(_) => {
  3631	                    this.command_menu_highlight = 0;
  3632	                    cx.notify();
  3633	                }
  3634	                InputBarEvent::Submit { draft, mode, .. } => {
  3635	                    let trimmed = draft.trim();
  3636	                    let command = trimmed
  3637	                        .strip_prefix('/')
  3638	                        .and_then(|line| line.split_whitespace().next())
  3639	                        .and_then(|name| {
  3640	                            let session_id = this.runtime.read(cx).active_session_id.clone()?;
  3641	                            this.command_catalog
  3642	                                .get(session_id.as_str())
  3643	                                .and_then(|commands| {
  3644	                                    commands.iter().find(|command| {
  3645	                                        command.name == name
  3646	                                            || (matches!(
  3647	                                                command.name.as_str(),
  3648	                                                "goal"
  3649	                                                    | "plan"
  3650	                                                    | "feedback"
  3651	                                                    | "compact"
  3652	                                                    | "permission"
  3653	                                                    | "export"
  3654	                                            ) && cx
  3655	                                                .t("command", &format!("token.{}", command.name))
  3656	                                                == name)
  3657	                                    })
  3658	                                })
  3659	                                .cloned()
  3660	                        });
  3661	                    if let Some(command) = command {
  3662	                        let canonical = format!("/{}", command.name);
  3663	                        let bare = trimmed == canonical
  3664	                            || (matches!(
  3665	                                command.name.as_str(),
  3666	                                "goal" | "plan" | "feedback" | "compact" | "permission" | "export"
  3667	                            ) && trimmed
  3668	                                == format!(
  3669	                                    "/{}",
  3670	                                    cx.t("command", &format!("token.{}", command.name))
  3671	                                ));
  3672	                        if bare || command.input.is_some() {
  3673	                            let separator = trimmed.find(char::is_whitespace);
  3674	                            let args = separator
  3675	                                .map(|index| trimmed[index..].trim_start())
  3676	                                .unwrap_or("");
  3677	                            let line = if args.is_empty() {
  3678	                                canonical
  3679	                            } else {
  3680	                                format!("{canonical} {args}")
  3681	                            };
  3682	                            this.execute_command_line(line, true, cx);
  3683	                            return;
  3684	                        }
  3685	                    }
  3686	                    this.submit_composer_admission(draft.clone(), *mode, cx);
  3687	                }
  3688	                InputBarEvent::SteerQueue => this.steer_composer_queue(cx),
  3689	                InputBarEvent::UploadsHeld(text) => {
  3690	                    let text = text.to_string();
  3691	                    this.runtime.update(cx, |runtime, cx| {
  3692	                        runtime.error = Some(text);
  3693	                        cx.notify();
  3694	                    });
  3695	                }
  3696	                InputBarEvent::Stop => this.stop_composer(cx),
  3697	                InputBarEvent::RetryContinuation => this.retry_composer_continuation(cx),
  3698	                InputBarEvent::ToggleCommandMenu => {
  3699	                    let focus = this.composer.read(cx).editor().read(cx).focus_handle(cx);
  3700	                    window.focus(&focus);
  3701	                    this.toggle_composer_command_menu(cx);
  3702	                }
  3703	                InputBarEvent::CommandMenuKey(key) => {
  3704	                    this.handle_command_menu_key(key, cx);
  3705	                }
  3706	                InputBarEvent::RequestWorkspace => this.toggle_workspace_picker(window, cx),
  3707	            },
  3708	        );
  3709	        let workspace_view_store = WorkspaceViewStore::new();
  3710	        let workspace_snapshot = BrowserSnapshot {
  3711	            wide: true,
  3712	            group_by: SessionGroupBy::Workspace,
  3713	            order_by: workspace_view_store.state().order_by,
  3714	            archived_filter: workspace_view_store.state().archived_filter,
  3715	            directory_flow_available: true,
  3716	            search_result_limit: api::SESSION_SEARCH_RESULT_LIMIT,
  3717	            ..BrowserSnapshot::default()
  3718	        };
  3719	        let workspace_browser = cx.new(|cx| WorkspaceBrowser::new(workspace_snapshot.clone(), cx));
  3720	        let mut right_controller = SidebarRightController::new("local-session");
  3721	        right_controller.hide();
  3722	        let initial_backend_revision = runtime.read(cx).backend_revision;
  3723	        let launch_backend_error = host_bridge.backend_error.clone();
  3724	        let runtime_subscription = cx.observe(&runtime, |this, runtime, cx| {
  3725	            let (projections, central_events, revision, state) =
  3726	                runtime.update(cx, |runtime, _| {
  3727	                    (
  3728	                        runtime.composer_projections,
  3729	                        runtime.take_central_events(),
  3730	                        runtime.backend_revision,
  3731	                        runtime.backend_state.clone(),
  3732	                    )
  3733	                });
  3734	            if let Some(events) = central_events
  3735	                && let Err(error) = this.central_engine.replace_window(events)
  3736	            {
  3737	                eprintln!("dsh-gpui: conversation engine rejected window: {error}");
  3738	            }
  3739	            if revision != this.backend_revision {
  3740	                this.backend_revision = revision;
  3741	                this.apply_backend_state(state, cx);
  3742	            }
  3743	            this.context_meter
  3744	                .update(projections.context_pressure, projections.context_breakdown);
  3745	            cx.notify();
  3746	        });
  3747	        let right_sidebar = cx.new(|_| {
  3748	            let mut view = SidebarRightView::new(right_controller);
  3749	            view.render_body = Some(sidebar_right_body);
  3750	            view
  3751	        });
  3752	        let terminal_shutdown = cx.on_app_quit(|this, _| {
  3753	            for presentation in this.terminal_presentations.values_mut() {
  3754	                presentation.unmount();
  3755	            }
  3756	            async move {}
  3757	        });
  3758	        let workspace_events = cx.subscribe(&workspace_browser, |this, _, event, cx| {
  3759	            this.handle_workspace_browser_event(event.clone(), cx);
  3760	            cx.notify();
  3761	        });
  3762	        let overlay_copy = workspace_copy(
  3763	            cx.try_global::<Catalog>()
  3764	                .map_or(Locale::En, |catalog| catalog.locale()),
  3765	        );
  3766	        let session_rename_dialog = cx.new(|cx| SessionRenameView::new(overlay_copy, cx));
  3767	        let session_rename_events = cx.subscribe(&session_rename_dialog, |this, _, event, cx| {
  3768	            match event {
  3769	                SessionRenameEvent::RenameRequested { session_id, title } => {
  3770	                    this.confirm_session_rename(session_id, title, cx);
  3771	                }
  3772	                SessionRenameEvent::Settled => {
  3773	                    this.session_rename_dialog
  3774	                        .update(cx, |dialog, cx| dialog.settle(cx));
  3775	                }
  3776	            }
  3777	            cx.notify();
  3778	        });
  3779	        let workspace_dialogs = cx.new(|cx| WorkspaceDialogsView::new(overlay_copy, cx));
  3780	        let workspace_dialog_events = cx.subscribe(&workspace_dialogs, |this, _, event, cx| {
  3781	            match event {
  3782	                WorkspaceDialogEvent::RenameRequested {
  3783	                    workspace_id,
  3784	                    title,
  3785	                } => {
  3786	                    this.confirm_workspace_rename(workspace_id, title, cx);
  3787	                }
  3788	                WorkspaceDialogEvent::DeleteRequested { workspace_id } => {
  3789	                    this.confirm_workspace_delete(workspace_id, cx);
  3790	                }
  3791	                WorkspaceDialogEvent::Settled => {}
  3792	            }
  3793	            cx.notify();
  3794	        });
  3795	        let archive_confirm_dialog = cx.new(|cx| SessionArchiveConfirmView::new(overlay_copy, cx));
  3796	        let archive_confirm_events = cx.subscribe(&archive_confirm_dialog, |this, _, event, cx| {
  3797	            match event {
  3798	                ArchiveConfirmEvent::StopAndArchiveRequested { session_id } => {
  3799	                    this.stop_and_archive_session(session_id, cx);
  3800	                }
  3801	                ArchiveConfirmEvent::Settled => {
  3802	                    this.archive_confirm_dialog
  3803	                        .update(cx, |dialog, cx| dialog.settle(cx));
  3804	                }
  3805	            }
  3806	            cx.notify();
  3807	        });
  3808	        let workspace_toast = cx.new(|cx| WorkspaceToastView::new(overlay_copy, cx));
  3809	        let workspace_toast_events = cx.subscribe(&workspace_toast, |this, _, event, cx| {
  3810	            match event {
  3811	                WorkspaceToastEvent::Done => {
  3812	                    this.workspace_toast
  3813	                        .update(cx, |toast, cx| toast.dismiss(cx));
  3814	                }
  3815	                WorkspaceToastEvent::Action { action, session_id } => {
  3816	                    this.workspace_toast
  3817	                        .update(cx, |toast, cx| toast.dismiss(cx));
  3818	                    match action {
  3819	                        ToastActionId::UndoArchive => {
  3820	                            if let Some(session_id) = session_id {
  3821	                                this.unarchive_workspace_session(session_id, cx);
  3822	                            }
  3823	                        }
  3824	                        ToastActionId::ShowArchived => {
  3825	                            this.workspace_view_store
  3826	                                .set_archived_filter(ArchivedFilter::Show);
  3827	                            this.publish_workspace_snapshot(cx);
  3828	                        }
  3829	                        ToastActionId::OpenForkSource => {
  3830	                            if let Some(session_id) = session_id {
  3831	                                this.open_session_or_archived_notice(session_id, cx);
  3832	                            }
  3833	                        }
  3834	                    }
  3835	                }
  3836	            }
  3837	            cx.notify();
  3838	        });
  3839	        let registry = DefinitionRegistry::new();
  3840	        let central_effects = register_central_definitions(&registry)
  3841	            .expect("central workflow definitions register once");
  3842	        let central_engine = CentralConversationEngine::new(registry);
  3843	
  3844	        let entity = cx.entity();
  3845	        let sidebar_entity = entity.clone();
  3846	        let sidebar_dispatch: sidebar_shell::Dispatch = Rc::new(move |action, window, cx| {
  3847	            let _ = sidebar_entity.update(cx, |this, cx| {
  3848	                this.handle_sidebar_action(action, window, cx)
  3849	            });
  3850	        });
  3851	        let stats_entity = entity.clone();
  3852	        let composer_stats_dispatch: StatsPillDispatch = Rc::new(move |gesture, _window, cx| {
  3853	            let _ = stats_entity.update(cx, |this, cx| {
  3854	                stats_pills::apply_stats_pill_gesture(&mut this.composer_stats_open, gesture);
  3855	                cx.notify();
  3856	            });
  3857	        });
  3858	        let meter_entity = entity.clone();
  3859	        let context_meter_dispatch: ContextMeterDispatch = Rc::new(move |gesture, _window, cx| {
  3860	            let _ = meter_entity.update(cx, |this, cx| {
  3861	                match gesture {
  3862	                    ContextMeterGesture::Toggle => this.context_meter.toggle(),
  3863	                    ContextMeterGesture::Close => this.context_meter.close(),
  3864	                }
  3865	                cx.notify();
  3866	            });
  3867	        });
  3868	        let hero_entity = entity.clone();
  3869	        let hero_dispatch: Rc<dyn Fn(HeroGesture, &mut Window, &mut App)> =
  3870	            Rc::new(move |gesture, window, cx| {
  3871	                let _ = hero_entity.update(cx, |this, cx| match gesture {
  3872	                    HeroGesture::ToggleWorkspaceMenu => this.toggle_workspace_picker(window, cx),
  3873	                });
  3874	            });
  3875	        let settings_entity = entity;
  3876	        let settings_dispatch: settings_shell::Dispatch = Rc::new(move |gesture, window, cx| {
  3877	            let _ = settings_entity.update(cx, |this, cx| {
  3878	                this.handle_settings_gesture(gesture, window, cx)
  3879	            });
  3880	        });
  3881	        let locale = cx.global::<Catalog>().locale();
  3882	
  3883	        let agent_preset_remote = NativeAgentPresetsRemote::new(host_bridge.clone());
  3884	        let agent_preset_form = AgentPresetSnapshotStore::new(PresetFormSnapshot {
  3885	            status: ConfigFormStatus::Loading,
  3886	            writable: false,
  3887	            revision: None,
  3888	        });
  3889	        let agent_preset_revision_form = agent_preset_form.clone();
  3890	        let agent_preset_settings = NativeSettingsUpdateRemote::new(
  3891	            host_bridge.clone(),
  3892	            Rc::new(move |namespace, revision| {
  3893	                if namespace == AGENT_PRESET_SETTINGS_NS {
  3894	                    agent_preset_revision_form.update(|form| {
  3895	                        form.revision = Some(revision);
  3896	                    });
  3897	                }
  3898	            }),
  3899	        );
  3900	        let agent_preset_developer_tools = AgentPresetSnapshotStore::new(false);
  3901	        let agent_preset_copy =
  3902	            Rc::new(dsh_client_ui_agent_preset::units::u154b::AgentPresetCopy { locale });
  3903	        let agent_preset_section_controller = AgentPresetSectionController::new(
  3904	            agent_preset_remote.clone(),
  3905	            agent_preset_settings,
  3906	            Rc::new(agent_preset_form.clone()),
  3907	            agent_preset_copy,
  3908	        );
  3909	        let agent_preset_current_session = Rc::new(RefCell::new(None::<SeatSession>));
  3910	        let agent_preset_stage: SharedStage = Rc::new(RefCell::new(AgentPresetStage::default()));
  3911	        let agent_preset_seat_controller = AgentPresetSeatController::new(
  3912	            agent_preset_remote.clone(),
  3913	            {
  3914	                let current = agent_preset_current_session.clone();
  3915	                Rc::new(move || current.borrow().clone())
  3916	            },
  3917	            agent_preset_stage.clone(),
  3918	        );
  3919	        let agent_preset_roster_controller =
  3920	            AgentPresetSettingsController::new(agent_preset_remote.clone());
  3921	        let shell_for_creator = cx.entity();
  3922	        let start_creator_draft = {
  3923	            Rc::new(move |_: &mut Window, cx: &mut App| {
  3924	                let _ = shell_for_creator.update(cx, |this, cx| {
  3925	                    this.start_creator_session(cx);
  3926	                });
  3927	            }) as dsh_client_ui_agent_preset::units::u154a::Action
  3928	        };
  3929	        let agent_preset_seat_actions = {
  3930	            let load = {
  3931	                let controller = agent_preset_seat_controller.clone();
  3932	                Rc::new(move |_: &mut Window, cx: &mut App| {
  3933	                    let controller = controller.clone();
  3934	                    cx.spawn(async move |_| {
  3935	                        controller.load().await;
  3936	                    })
  3937	                    .detach();
  3938	                }) as dsh_client_ui_agent_preset::units::u154a::Action
  3939	            };
  3940	            let select = {
  3941	                let controller = agent_preset_seat_controller.clone();
  3942	                let analytics_bridge = host_bridge.clone();
  3943	                let coding_tools = agent_preset_developer_tools.clone();
  3944	                let current_session = agent_preset_current_session.clone();
  3945	                Rc::new(move |id: &str, _: &mut Window, cx: &mut App| {
  3946	                    let controller = controller.clone();
  3947	                    let analytics_bridge = analytics_bridge.clone();
  3948	                    let coding_tools = coding_tools.clone();
  3949	                    let current_session = current_session.clone();
  3950	                    let id = id.to_owned();
  3951	                    cx.spawn(async move |_| {
  3952	                        let bound = current_session.borrow().is_some();
  3953	                        let from = controller.store().snapshot().current.clone();
  3954	                        let outcome = controller.select(&id).await;
  3955	                        use dsh_client_ui_agent_preset::units::u154b::analytics::{
  3956	                            AnalyticsMode, analytics_mode,
  3957	                        };
  3958	                        let accepted = matches!(outcome, AgentPresetApplyOutcome::Applied)
  3959	                            || (matches!(outcome, AgentPresetApplyOutcome::Staged) && !bound);
  3960	                        let (Some(switch_from), Some(switch_to)) =
  3961	                            (analytics_mode(&from), analytics_mode(&id))
  3962	                        else {
  3963	                            return;
  3964	                        };
  3965	                        if !accepted
  3966	                            || switch_to == AnalyticsMode::Other
  3967	                            || switch_from == switch_to
  3968	                        {
  3969	                            return;
  3970	                        }
  3971	                        let event = json!({
  3972	                            "eventName": "agent_preset_switch",
  3973	                            "timestamp": chrono::Utc::now().timestamp_millis(),
  3974	                            "attributes": {
  3975	                                "switch_from": switch_from.as_str(),
  3976	                                "switch_to": switch_to.as_str(),
  3977	                                "code_work_view_enabled": *coding_tools.snapshot(),
  3978	                            },
  3979	                        });
  3980	                        let _ = analytics_bridge
  3981	                            .rpc_local_object("productAnalytics/report", json!({ "event": event }))
  3982	                            .await;
  3983	                    })
  3984	                    .detach();
  3985	                }) as dsh_client_ui_agent_preset::units::u154a::IdAction
  3986	            };
  3987	            let dismiss_refusal = {
  3988	                let controller = agent_preset_seat_controller.clone();
  3989	                Rc::new(
  3990	                    move |_: &dsh_client_ui_agent_preset::units::u154a::model::SeatError,
  3991	                          _: &mut Window,
  3992	                          _: &mut App| {
  3993	                        if let Some(error) = controller.store().snapshot().error.clone() {
  3994	                            controller.dismiss_refusal(&error);
  3995	                        }
  3996	                    },
  3997	                )
  3998	            };
  3999	            let introduced = {
  4000	                let controller = agent_preset_seat_controller.clone();
  4001	                Rc::new(move |_: &mut Window, _: &mut App| {
  4002	                    controller.introduced();
  4003	                }) as dsh_client_ui_agent_preset::units::u154a::Action
  4004	            };
  4005	            SeatActions {
  4006	                load,
  4007	                select,
  4008	                dismiss_refusal,
  4009	                introduced,
  4010	            }
  4011	        };
  4012	        let agent_preset_seat = cx.new(|cx| {
  4013	            AgentPresetSeatView::new(
  4014	                AgentPresetCopy::new(locale),
  4015	                agent_preset_seat_actions,
  4016	                window,
  4017	                cx,
  4018	            )
  4019	        });
  4020	        {
  4021	            let roster = agent_preset_roster_controller.clone();
  4022	            cx.spawn(async move |_, _| roster.load().await).detach();
  4023	        }
  4024	        let agent_preset_actions = {
  4025	            let controller = agent_preset_section_controller.clone();
  4026	            let load = {
  4027	                let controller = controller.clone();
  4028	                Rc::new(move |_: &mut Window, cx: &mut App| {
  4029	                    let controller = controller.clone();
  4030	                    cx.spawn(async move |_| {
  4031	                        controller.load().await;
  4032	                    })
  4033	                    .detach();
  4034	                }) as dsh_client_ui_agent_preset::units::u154a::Action
  4035	            };
  4036	            let view = {
  4037	                let controller = controller.clone();
  4038	                Rc::new(move |id: &str, _: &mut Window, cx: &mut App| {
  4039	                    let controller = controller.clone();
  4040	                    let id = id.to_owned();
  4041	                    cx.spawn(async move |_| {
  4042	                        controller.view(&id).await;
  4043	                    })
  4044	                    .detach();
  4045	                }) as dsh_client_ui_agent_preset::units::u154a::IdAction
  4046	            };
  4047	            let close_view = {
  4048	                let controller = controller.clone();
  4049	                Rc::new(move |_: &mut Window, _: &mut App| {
  4050	                    controller.close_view();
  4051	                }) as dsh_client_ui_agent_preset::units::u154a::Action
  4052	            };
  4053	            let make_default = {
  4054	                let controller = controller.clone();
  4055	                let seat = agent_preset_seat_controller.clone();
  4056	                let roster = agent_preset_roster_controller.clone();
  4057	                let form = agent_preset_form.clone();
  4058	                Rc::new(move |id: &str, _: &mut Window, cx: &mut App| {
  4059	                    let controller = controller.clone();
  4060	                    let seat = seat.clone();
  4061	                    let roster = roster.clone();
  4062	                    let form = form.clone();
  4063	                    let id = id.to_owned();
  4064	                    cx.spawn(async move |_| {
  4065	                        let sync = seat.blank_session_id().map(|expected| {
  4066	                            let seat = seat.clone();
  4067	                            Rc::new(move |selected: String| {
  4068	                                let seat = seat.clone();
  4069	                                let expected = expected.clone();
  4070	                                async move { seat.sync_blank_session(&expected, &selected).await }
  4071	                                    .boxed_local()
  4072	                            })
  4073	                                as dsh_client_ui_agent_preset::units::u154b::section_store::BlankSessionSync
  4074	                        });
  4075	                        let revision = form.snapshot().revision;
  4076	                        controller.make_default(&id, sync).await;
  4077	                        // The oracle's settings-document invalidation refreshes
  4078	                        // every roster surface after the write; this transport has
  4079	                        // no document event, so the committed revision is the signal.
  4080	                        if form.snapshot().revision != revision {
  4081	                            seat.load().await;
  4082	                            roster.load().await;
  4083	                        }
  4084	                    })
  4085	                    .detach();
  4086	                }) as dsh_client_ui_agent_preset::units::u154a::IdAction
  4087	            };
  4088	            let close_settings = {
  4089	                let dispatch = settings_dispatch.clone();
  4090	                Rc::new(move |window: &mut Window, cx: &mut App| {
  4091	                    dispatch(settings_shell::Gesture::Close, window, cx);
  4092	                }) as dsh_client_ui_agent_preset::units::u154a::Action
  4093	            };
  4094	            SectionActions {
  4095	                load,
  4096	                view,
  4097	                close_view,
  4098	                make_default,
  4099	                start_creator_draft: Some(start_creator_draft),
  4100	                close_settings,
  4101	            }
  4102	        };
  4103	        let agent_preset_section = cx.new(|cx| {
  4104	            AgentPresetSectionView::new(
  4105	                AgentPresetCopy::new(locale),
  4106	                agent_preset_actions,
  4107	                window,
  4108	                cx,
  4109	            )
  4110	        });
  4111	        let agent_preset_section_observation =
  4112	            dsh_client_ui_agent_preset::units::u154b::gpui_bind::observe_store(
  4113	                agent_preset_section_controller.store(),
  4114	                cx,
  4115	            );
  4116	        let agent_preset_seat_observation =
  4117	            dsh_client_ui_agent_preset::units::u154b::gpui_bind::observe_store(
  4118	                agent_preset_seat_controller.store(),
  4119	                cx,
  4120	            );
  4121	        let agent_preset_roster_observation =
  4122	            dsh_client_ui_agent_preset::units::u154b::gpui_bind::observe_store(
  4123	                &agent_preset_roster_controller.store,
  4124	                cx,
  4125	            );
  4126	        let account_ui = cx.new(|_| AccountUi::new(locale, false));
  4127	        let account_events = cx.subscribe(&account_ui, |this, _, command, cx| {
  4128	            this.handle_account_command(command.clone(), cx);
  4129	        });
  4130	        let notification_locale = Arc::new(std::sync::Mutex::new(locale.code().to_owned()));
  4131	        let notification_remote = Arc::new(NativeNotificationRemote {
  4132	            bridge: host_bridge.clone(),
  4133	            locale: notification_locale,
  4134	        });
  4135	        let notification_client = create_notification_client(
  4136	            notification_remote,
  4137	            locale.code(),
  4138	            Arc::new(|| ABSENT_POLL_INTERVAL_MS),
  4139	            runtime_handle.clone(),
  4140	        );
  4141	        let notice_events_sender = host_events.clone();
  4142	        let notice_store_subscription =
  4143	            notification_client.notices.subscribe(Arc::new(move || {
  4144	                let _ = notice_events_sender.send(HostEvent {
  4145	                    method: "account/notifications-updated",
  4146	                    result: Ok(Value::Null),
  4147	                });
  4148	            }));
  4149	        let notice_stack = cx.new(|_| {
  4150	            NoticeStack::new(
  4151	                account_notifications::Controller::new(locale.code().to_owned()),
  4152	                locale,
  4153	            )
  4154	        });
  4155	        let notice_events = cx.subscribe(&notice_stack, |this, _, interaction, cx| {
  4156	            notice_interaction(&this.notification_client.lifecycle, interaction);
  4157	            if interaction.event == account_notifications::Event::CtaClicked {
  4158	                this.settings_state.open();
  4159	                this.settings_state.select("account".to_owned());
  4160	                this.refresh_account_data(cx);
  4161	            }
  4162	            cx.notify();
  4163	        });
  4164	        let launcher_notices = notice_stack.clone();
  4165	        account_ui.update(cx, |ui, cx| {
  4166	            ui.set_notifications(
  4167	                Box::new(move |_| launcher_notices.clone().into_any_element()),
  4168	                cx,
  4169	            );
  4170	        });
  4171	        let models_store = ModelsSettingsStore::new(
  4172	            NativeModelsHost::new(host_bridge.clone()),
  4173	            NativeSettingsSchema::new(),
  4174	        );
  4175	        let settings_sections = SettingsSectionRegistry::new();
  4176	        let settings_section_registrations = register_product_settings_sections(&settings_sections);
  4177	
  4178	        let models_section = cx.new(|cx| NativeModelsSection::new(host_bridge.clone(), window, cx));
  4179	        let browser_settings_report = activate_static_settings_manifest();
  4180	        let manual_workspace = WorkspaceBackend::current();
  4181	        let (workspace, workspace_error) = match &manual_workspace {
  4182	            Ok(workspace) => (Some(workspace.clone()), None),
  4183	            Err(error) => (None, Some(error.clone())),
  4184	        };
  4185	        let files_navigator =
  4186	            cx.new(|cx| FilesNavigatorView::new(FilesController::new(Vec::new()), cx));
  4187	        let document_preview = cx.new(|cx| DocumentPreview::new(locale, cx));
  4188	        let open_toast_source = OpenInAppToastSource::new(false);
  4189	        let open_toast = cx.new(|_| OpenInAppToast::new(open_toast_source.clone()));
  4190	        let open_path_cell = Rc::new(RefCell::new(None::<String>));
  4191	        let execute = {
  4192	            let handle = runtime_handle.clone();
  4193	            let open_path_cell = open_path_cell.clone();
  4194	            Rc::new(move |operation: OpenTargetOperation| {
  4195	                let path = open_path_cell.borrow().clone();
  4196	                let handle = handle.clone();
  4197	                Box::pin(async move {
  4198	                    let Some(path) = path else {
  4199	                        return OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError);
  4200	                    };
  4201	                    let (tx, rx) = tokio::sync::oneshot::channel();
  4202	                    handle.spawn(async move {
  4203	                        let outcome = open_target_path(&path, operation).await;
  4204	                        let _ = tx.send(outcome);
  4205	                    });
  4206	                    rx.await
  4207	                        .unwrap_or(OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError))
  4208	                }) as futures::future::LocalBoxFuture<'static, OpenInAppOutcome>
  4209	            })
  4210	        };
  4211	        let report = {
  4212	            let source = open_toast_source.clone();
  4213	            Rc::new(move |outcome: OpenInAppOutcome| source.report(outcome))
  4214	        };
  4215	        let open_target = cx.new(|_| {
  4216	            OpenTargetButton::new(OpenTargetSpec {
  4217	                kind: OpenTargetKind::Directory,
  4218	                applications: Vec::new(),
  4219	                default_id: None,
  4220	                failed: false,
  4221	                busy: false,
  4222	                loading: true,
  4223	                prominent: false,
  4224	                shortcut_keys: None,
  4225	                execute: execute.clone(),
  4226	                report: report.clone(),
  4227	                refresh: None,
  4228	            })
  4229	        });
  4230	        let files_events = cx.observe(&files_navigator, |this, navigator, cx| {
  4231	            this.navigator_changed(navigator, cx);
  4232	        });
  4233	        let files_context_events = cx.subscribe(&files_navigator, |this, _, event, cx| {
  4234	            if let FilesNavigatorEvent::ContextMenu { path, kind, x, y } = event {
  4235	                this.file_context_menu = Some(FileContextMenuState {
  4236	                    path: path.clone(),
  4237	                    directory: *kind == FileEntryKind::Directory,
  4238	                    x: *x,
  4239	                    y: *y,
  4240	                });
  4241	                cx.notify();
  4242	            }
  4243	        });
  4244	        let document_events = cx.subscribe(&document_preview, |this, _, event, cx| {
  4245	            this.document_event(event, cx);
  4246	        });
  4247	
  4248	        let language = locale.code();
  4249	        let sidebar_panels = vec![
  4250	            SidebarPanelMetadata {
  4251	                id: "plugins".into(),
  4252	                order: 0,
  4253	                label: plugin_copy(language, "panel", &[]),
  4254	                icon_glyph: "plugin-pinwheel-outline",
  4255	                trailing_badge: None,
  4256	            },
  4257	            SidebarPanelMetadata {
  4258	                id: "schedules".into(),
  4259	                order: 10,
  4260	                label: ScheduleCopy::manager(language).template("panel").to_owned(),
  4261	                icon_glyph: "clock-outline",
  4262	                trailing_badge: None,
  4263	            },
  4264	        ];
  4265	        let sidebar_panel_actions = vec![SidebarPanelActionsOccupant::EntryCustomization];
  4266	        let sidebar_open = f32::from(window.viewport_size().width) >= layout::SIDEBAR_AUTO_COLLAPSE;
  4267	        let mut sidebar_state = SidebarState::default();
  4268	        sidebar_state.collapsed = !sidebar_open;
  4269	        sidebar_state.width = layout::SIDEBAR_DEFAULT;
  4270	        sidebar_state.has_entry_actions = !sidebar_panel_actions.is_empty();
  4271	        let mut sidebar_more_focus = SidebarMoreFocus {
  4272	            anchor: cx.focus_handle(),
  4273	            browse: cx.focus_handle(),
  4274	            create: cx.focus_handle(),
  4275	            entries: HashMap::new(),
  4276	        };
  4277	        for panel in &sidebar_panels {
  4278	            if panel.id != sidebar_shell::FIXED_PANEL_ID {
  4279	                sidebar_more_focus.entries.insert(
  4280	                    panel.id.clone(),
  4281	                    EntryFocusHandles {
  4282	                        row: cx.focus_handle(),
  4283	                        pin: cx.focus_handle(),
  4284	                    },
  4285	                );
  4286	            }
  4287	        }
  4288	        let (shortcut_registry, shortcut_copy) =
  4289	            shortcuts::create_registry(locale, host_events.clone());
  4290	        let shortcut_persistence =
  4291	            shortcuts::create_persistence(Arc::clone(&shortcut_registry), host_events.clone());
  4292	        let registry_events = host_events.clone();
  4293	        let shortcut_registry_unsubscribe = shortcut_registry.subscribe(Box::new(move || {
  4294	            let _ = registry_events.send(HostEvent {
  4295	                method: "shortcuts/changed",
  4296	                result: Ok(Value::Null),
  4297	            });
  4298	        }));
  4299	        let shortcut_platform = shortcut_registry.platform;
  4300	        let describe = Rc::new(move |chord: &shortcut_ui::Chord| {
  4301	            shortcuts::describe_chord(chord, shortcut_platform)
  4302	        });
  4303	        let validate_registry = Arc::clone(&shortcut_registry);
  4304	        let validate = Rc::new(move |id: &str, chord: &shortcut_ui::Chord| {
  4305	            let (issue, mut conflicts) = shortcuts::validate_chord(&validate_registry, chord);
  4306	            conflicts.retain(|conflict| conflict != id);
  4307	            (issue, conflicts)
  4308	        });
  4309	        let recording_events = host_events.clone();
  4310	        let recording_hook: Rc<dyn Fn(bool)> = Rc::new(move |active| {
  4311	            let _ = recording_events.send(HostEvent {
  4312	                method: "shortcuts/recording",
  4313	                result: Ok(Value::Bool(active)),
  4314	            });
  4315	        });
  4316	        let shortcut_reference = cx.new(|cx| {
  4317	            let mut reference = ReferenceView::new(
  4318	                locale,
  4319	                shortcuts::ui_platform(shortcut_registry.platform),
  4320	                Rc::new(gpui_key_identity),
  4321	                describe,
  4322	                validate,
  4323	                cx,
  4324	            );
  4325	            reference.set_recording_hook(recording_hook);
  4326	            reference
  4327	        });
  4328	        let shortcut_write_events = cx.subscribe(&shortcut_reference, |this, _, event, cx| {
  4329	            this.handle_shortcut_write(event.write.clone(), cx);
  4330	        });
  4331	        {
  4332	            let persistence = Arc::clone(&shortcut_persistence);
  4333	            runtime_handle.spawn(async move {
  4334	                persistence.read_current().await;
  4335	            });
  4336	        }
  4337	        let shortcut_system = shortcuts::ShortcutSystem {
  4338	            registry: shortcut_registry,
  4339	            persistence: shortcut_persistence,
  4340	            copy: shortcut_copy,
  4341	        };
  4342	        let (terminal_roster_sender, terminal_roster_receiver) = mpsc::channel();
  4343	        let mut settings_onboarding_registry =
  4344	            settings_shell::SettingsOnboardingRegistry::default();
  4345	        settings_onboarding_registry.register("welcome-notice", -100);
  4346	        settings_onboarding_registry.register("deepseek-official", 0);
  4347	        let onboarding_use_api_key = Rc::new(RefCell::new(None));
  4348	        let plugin_manager_surface = cx.new(|cx| {
  4349	            plugin_manager::PluginManagerSurface::new(
  4350	                host_bridge.clone(),
  4351	                host_events.clone(),
  4352	                locale,
  4353	                f32::from(window.viewport_size().width),
  4354	                window,
  4355	                cx,
  4356	            )
  4357	        });
  4358	        let (remote_connection_clipboard_sender, remote_connection_clipboard_receiver) =
  4359	            mpsc::channel();
  4360	        let theme_runtime = ThemeRuntime::new(
  4361	            None,
  4362	            matches!(
  4363	                appearance_from_window(window.appearance()),
  4364	                Appearance::Dark
  4365	            ),
  4366	            None,
  4367	        );
  4368	        let appearance_row =
  4369	            cx.new(|cx| ThemeAppearanceRow::new(theme_runtime.clone(), locale.code(), cx));
  4370	        let font_settings_group =
  4371	            cx.new(|cx| FontSettingsGroup::new(theme_runtime.clone(), locale.code(), window, cx));
  4372	        let transcript_bridge = host_bridge.clone();
  4373	        let transcript_events = host_events.clone();
  4374	        let transcript_settings = cx.new(|_| {
  4375	            TranscriptViewRowView::new(Arc::new(move |selection, _, _| {
  4376	                let (key, value) = match selection {
  4377	                    TranscriptPreferenceSelection::Mode(mode) => ("transcriptView", mode.as_str()),
  4378	                    TranscriptPreferenceSelection::CollapseTiming(timing) => {
  4379	                        ("collapseTiming", timing.as_str())
  4380	                    }
  4381	                    TranscriptPreferenceSelection::FoldedReplies(replies) => {
  4382	                        ("foldedReplies", replies.as_str())
  4383	                    }
  4384	                };
  4385	                transcript_bridge.spawn_rpc(
  4386	                    "settings/mutate",
  4387	                    vec![
  4388	                        json!("ui-chat"),
  4389	                        json!([{ "op": "set", "path": [key], "value": value }]),
  4390	                    ],
  4391	                    transcript_events.clone(),
  4392	                );
  4393	            }))
  4394	        });
  4395	        let enter_bridge = host_bridge.clone();
  4396	        let enter_events = host_events.clone();
  4397	        let enter_behavior_row = cx.new(|cx| {
  4398	            EnterBehaviorRow::new(
  4399	                InputSubmitMode::Queue,
  4400	                move |behavior| {
  4401	                    let value = match behavior {
  4402	                        InputSubmitMode::Queue => "queue",
  4403	                        InputSubmitMode::Steer => "steer",
  4404	                    };
  4405	                    enter_bridge.spawn_rpc(
  4406	                        "settings/mutate",
  4407	                        vec![
  4408	                            json!("ui-conversation"),
  4409	                            json!([{ "op": "set", "path": ["busyEnter"], "value": value }]),
  4410	                        ],
  4411	                        enter_events.clone(),
  4412	                    );
  4413	                },
  4414	                cx,
  4415	            )
  4416	        });
  4417	        let appearance_events = cx.observe(&appearance_row, |this, _, cx| {
  4418	            this.theme_rows_changed(cx);
  4419	        });
  4420	        let font_events = cx.observe(&font_settings_group, |this, _, cx| {
  4421	            this.theme_rows_changed(cx);
  4422	        });
  4423	        let theme_snapshot = theme_runtime.snapshot();
  4424	        let default_text_family = cx.theme().typography.text_family.to_string();
  4425	        let default_code_family = cx.theme().typography.code_family.to_string();
  4426	        let permission_invalidation_pending = Arc::new(AtomicBool::new(false));
  4427	        let settings_invalidation_pending = Arc::new(AtomicBool::new(false));
  4428	        start_permission_event_listener(
  4429	            host_bridge.clone(),
  4430	            host_events.clone(),
  4431	            permission_invalidation_pending.clone(),
  4432	            settings_invalidation_pending.clone(),
  4433	        );
  4434	        let permission_picker = cx.new(|cx| {
  4435	            PermissionPicker::new(
  4436	                PermissionSurface::Settings {
  4437	                    configured: None,
  4438	                    revision: 0,
  4439	                    writable: false,
  4440	                },
  4441	                locale,
  4442	                cx,
  4443	            )
  4444	        });
  4445	        let permission_events = cx.subscribe(&permission_picker, |this, _, mutation, cx| {
  4446	            this.select_permission_preset(mutation.clone(), cx);
  4447	        });
  4448	        let permission_session_picker = cx.new(|cx| {
  4449	            PermissionPicker::new(
  4450	                PermissionSurface::Session {
  4451	                    current: String::new(),
  4452	                    locked: true,
  4453	                    compact: false,
  4454	                },
  4455	                locale,
  4456	                cx,
  4457	            )
  4458	        });
  4459	        let permission_session_events =
  4460	            cx.subscribe(&permission_session_picker, |this, _, mutation, cx| {
  4461	                this.select_session_permission_preset(mutation.clone(), cx);
  4462	            });
  4463	
  4464	        let desktop_channel_path = launch::instance_directory().join("desktop/settings.json");
  4465	        let desktop_channel_bridge = Rc::new(DesktopChannelFileBridge::new(
  4466	            desktop_channel_path.clone(),
  4467	            settings_shell::DesktopUpdateChannel::Nightly,
  4468	        ));
  4469	        let channel_carrier: Rc<dyn DesktopChannelBridge> = desktop_channel_bridge.clone();
  4470	        let initial_channel = desktop_channel_bridge.state();
  4471	        let mut initial_update = DesktopUpdatePresentation::idle();
  4472	        initial_update.configuration_error = initial_channel.error;
  4473	        let update_open_bridge = desktop_channel_bridge.clone();
  4474	        let update_open_runtime = runtime_handle.clone();
  4475	        let update_open_action = Rc::new(move || {
  4476	            let bridge = update_open_bridge.clone();
  4477	            let path = desktop_channel_path.to_string_lossy().into_owned();
  4478	            let handle = update_open_runtime.clone();
  4479	            Box::pin(async move {
  4480	                // The packaged updater prompt is a separate coordinator seam. The
  4481	                // implemented carrier open action must still expose configuration
  4482	                // failures, so it reveals the durable settings document it reads.
  4483	                if bridge.state().error.is_none() {
  4484	                    return false;
  4485	                }
  4486	                let (tx, rx) = tokio::sync::oneshot::channel();
  4487	                handle.spawn(async move {
  4488	                    let outcome = open_target_path(&path, OpenTargetOperation::Reveal).await;
  4489	                    let _ = tx.send(matches!(outcome, OpenInAppOutcome::Revealed));
  4490	                });
  4491	                matches!(rx.await, Ok(true))
  4492	            }) as futures::future::LocalBoxFuture<'static, bool>
  4493	        });
  4494	        let desktop_update_bridge = Rc::new(ShellDesktopUpdateBridge::new(
  4495	            Some(channel_carrier),
  4496	            initial_update,
  4497	            update_open_action,
  4498	        ));
  4499	        let desktop_carrier_slots = Rc::new(RefCell::new(DesktopCarrierSlots::default()));
  4500	        let update_subscription = {
  4501	            let slots = desktop_carrier_slots.clone();
  4502	            desktop_update_bridge.subscribe(Box::new(move |presentation| {
  4503	                slots.borrow_mut().update = Some(presentation);
  4504	            }))
  4505	        };
  4506	        let channel_subscription = {
  4507	            let slots = desktop_carrier_slots.clone();
  4508	            desktop_channel_bridge.subscribe(Box::new(move |state| {
  4509	                slots.borrow_mut().channel = Some(state);
  4510	            }))
  4511	        };
  4512	        let mut terminal_sidebar = SidebarRightController::new("gpui-local");
  4513	        terminal_sidebar.hide();
  4514	        let mut this = Self {
  4515	            agent_presets: None,
  4516	            sidebar_open,
  4517	            sidebar_state,
  4518	            sidebar_panels,
  4519	            sidebar_panel_actions,
  4520	            sidebar_more_focus,
  4521	            sidebar_dispatch,
  4522	            settings_state: SettingsShellState::default(),
  4523	            settings_document: SettingsDocumentState::default(),
  4524	            settings_desktop_update: DesktopUpdateView::default(),
  4525	            settings_desktop_channel: DesktopChannelSource::new(),
  4526	            desktop_channel_bridge,
  4527	            desktop_update_bridge,
  4528	            desktop_channel_menu_open: false,
  4529	            desktop_channel_notice_timer: None,
  4530	            desktop_update_source: DesktopUpdateSource::new(),
  4531	            desktop_carrier_subscriptions: DesktopCarrierSubscriptions {
  4532	                channel: Some(channel_subscription),
  4533	                update: Some(update_subscription),
  4534	            },
  4535	            settings_nav_scroll: ScrollHandle::new(),
  4536	            settings_options_scroll: ScrollHandle::new(),
  4537	            settings_dispatch,
  4538	            settings_onboarding_registry,
  4539	            onboarding_mount: None,
  4540	            onboarding_use_api_key,
  4541	            onboarding_api_key_requested: false,
  4542	            onboarding_write_active: None,
  4543	            onboarding_write_queue: std::collections::VecDeque::new(),
  4544	            onboarding_write_failed: None,
  4545	            settings_sections,
  4546	            _settings_section_registrations: settings_section_registrations,
  4547	            settings_panel_focus: SettingsPanelFocus::new(cx),
  4548	            settings_trigger_focus: cx.focus_handle().tab_index(0).tab_stop(true),
  4549	            settings_previous_focus: None,
  4550	            settings_focus_pending: false,
  4551	            host_bridge,
  4552	            host_events,
  4553	            host_release_tracker: HostReleaseTracker::new(),
  4554	            settings_values: BTreeMap::new(),
  4555	            welcome_settings_revision: Arc::new(AtomicU64::new(u64::MAX)),
  4556	            settings_served: BTreeSet::new(),
  4557	            settings_loading: false,
  4558	            settings_describe_rerun: false,
  4559	            settings_describe_generation: 0,
  4560	            settings_writable: false,
  4561	            settings_error: launch_backend_error.clone(),
  4562	            language_menu_open: false,
  4563	            theme_runtime,
  4564	            appearance_row,
  4565	            font_settings_group,
  4566	            transcript_settings,
  4567	            enter_behavior_row,
  4568	            theme_snapshot,
  4569	            default_text_family,
  4570	            default_code_family,
  4571	            settings_descriptor_ready: false,
  4572	            permission_directory: PermissionDirectory::default(),
  4573	            permission_connection_generation: 1,
  4574	            permission_picker,
  4575	            permission_session_picker,
  4576	            permission_error: None,
  4577	            permission_descriptor_error: None,
  4578	            permission_refresh_after_pending: false,
  4579	            permission_invalidation_pending,
  4580	            settings_invalidation_pending,
  4581	            models_store,
  4582	            settings_account_section: None,
  4583	            _browser_settings_report: browser_settings_report,
  4584	            models_section,
  4585	            account_ui,
  4586	            account_watch: None,
  4587	            notification_client,
  4588	            notice_stack,
  4589	            _notice_store_subscription: notice_store_subscription,
  4590	            account_state: None,
  4591	            account_profile: None,
  4592	            account_balance: None,
  4593	            account_stream_failed: false,
  4594	            account_generation: 0,
  4595	            account_detail_generations: HashMap::new(),
  4596	            account_opened_attempt: None,
  4597	            account_returned_attempt: None,
  4598	            account_requests: HashMap::new(),
  4599	            agent_preset_section_controller,
  4600	            agent_preset_section,
  4601	            agent_preset_seat_controller,
  4602	            agent_preset_seat,
  4603	            agent_preset_roster_controller,
  4604	            agent_preset_stage,
  4605	            agent_preset_current_session,
  4606	            agent_preset_developer_tools,
  4607	            agent_preset_form,
  4608	            agent_preset_reconcile_requested: Rc::new(Cell::new(0)),
  4609	            agent_preset_reconcile_running: Rc::new(Cell::new(false)),
  4610	            _agent_preset_section_observation: agent_preset_section_observation,
  4611	            _agent_preset_seat_observation: agent_preset_seat_observation,
  4612	            _agent_preset_roster_observation: agent_preset_roster_observation,
  4613	            plugin_bundles: None,
  4614	            plugin_manager_surface,
  4615	            remote_connection_probe_started: false,
  4616	            remote_connection_available: false,
  4617	            remote_connection: None,
  4618	            remote_connection_pairing: Arc::new(std::sync::Mutex::new(None)),
  4619	            remote_connection_pairing_task: None,
  4620	            remote_connection_clipboard_sender,
  4621	            remote_connection_clipboard_receiver,
  4622	            _remote_connection_unsubscribers: Vec::new(),
  4623	            connection_indicator: if launch_backend_error.is_some() {
  4624	                Some(ConnectionIndicatorState::Disconnected)
  4625	            } else {
  4626	                Some(ConnectionIndicatorState::Connecting)
  4627	            },
  4628	            developer_tools: false,
  4629	            session_log_upload: false,
  4630	            action_cards_enabled: false,
  4631	            sidebar_width: layout::SIDEBAR_DEFAULT,
  4632	            sidebar_drag: None,
  4633	            right_split_drag: None,
  4634	            right_float_drag: None,
  4635	            right_tab_drag: None,
  4636	            right_strip_scrolls: HashMap::new(),
  4637	            last_viewport: f32::from(window.viewport_size().width),
  4638	            composer,
  4639	            composer_placeholder_mode: ComposerPlaceholderMode::Hero,
  4640	            composer_submitting: false,
  4641	            composer_submit_gate,
  4642	            composer_stats_open: ComposerStatsOpen::default(),
  4643	            composer_stats_mode: PerformanceUsageMode::default(),
  4644	            composer_stats_dispatch,
  4645	            command_catalog: BTreeMap::new(),
  4646	            command_catalog_loading: BTreeSet::new(),
  4647	            skill_catalog: BTreeMap::new(),
  4648	            skill_catalog_loading: BTreeSet::new(),
  4649	            command_menu_candidates: Rc::new(RefCell::new(Vec::new())),
  4650	            command_menu_highlight: 0,
  4651	            command_menu_dismissed: None,
  4652	            reference_menu: Rc::new(RefCell::new(None)),
  4653	            reference_menu_highlight: 0,
  4654	            reference_menu_dismissed: None,
  4655	            reference_menu_drilled: None,
  4656	            reference_menu_generation: 0,
  4657	            context_meter: ContextMeterState::default(),
  4658	            context_meter_dispatch,
  4659	            running_clock_active: Cell::new(false),
  4660	            workspace_browser,
  4661	            workspace_picker: None,
  4662	            workspace_picker_subscription: None,
  4663	            workspace_picker_open: false,
  4664	            pending_workspace_id: None,
  4665	            hero_dispatch,
  4666	            right_sidebar,
  4667	            workspace_snapshot,
  4668	            workspace_view_store,
  4669	            workspace_dirty: false,
  4670	            workspace_notice: None,
  4671	            workspace_notice_generation: 0,
  4672	            workspace_notice_timer: None,
  4673	            session_rename_dialog,
  4674	            workspace_dialogs,
  4675	            archive_confirm_dialog,
  4676	            workspace_toast,
  4677	            workspace_toast_seq: 0,
  4678	            workspace_search_request: 0,
  4679	            workspace_invalidation_key: 0,
  4680	            workspace_search_cancel: None,
  4681	            directory_picker: LocalDirectoryPicker::new(None),
  4682	            workspace_action_busy: false,
  4683	            toggle_focus: cx.focus_handle().tab_index(1).tab_stop(true),
  4684	            new_session_focus: cx.focus_handle().tab_index(2).tab_stop(true),
  4685	            terminal_focus: cx.focus_handle().tab_index(4).tab_stop(true),
  4686	            terminal_rename_focus: cx.focus_handle(),
  4687	            terminal_rename: None,
  4688	            terminal_sidebar,
  4689	            terminals: None,
  4690	            terminal_views: HashMap::new(),
  4691	            terminal_presentations: HashMap::new(),
  4692	            terminal_layouts: HashMap::new(),
  4693	            terminal_watches: HashMap::new(),
  4694	            terminal_roster_sender,
  4695	            terminal_roster_receiver,
  4696	            terminal_agent_controlled: HashMap::new(),
  4697	            terminal_shells: Vec::new(),
  4698	            terminal_shells_requested: false,
  4699	            terminal_shells_generation: 0,
  4700	            terminal_shell_cancellation: None,
  4701	            terminal_shell_menu_open: false,
  4702	            terminal_selected_shell: None,
  4703	            terminal_error: None,
  4704	            terminal_scrolls: HashMap::new(),
  4705	            terminal_pump_started: false,
  4706	            browser_store: Rc::new(RefCell::new(BrowserState::default())),
  4707	            browser_views: HashMap::new(),
  4708	            right_tab_menu: None,
  4709	            right_more_menu_open: false,
  4710	            right_unpinned_guide_entries: BTreeSet::new(),
  4711	            runtime,
  4712	            usage_open_turns: BTreeSet::new(),
  4713	            copied_turn: None,
  4714	            backend_revision: initial_backend_revision,
  4715	            transcript_list: ListState::new(0, ListAlignment::Bottom, px(600.0)),
  4716	            transcript_limits: ResidencyLimits::default(),
  4717	            compaction_interactions: RefCell::new(BTreeMap::new()),
  4718	            compaction_cancellations: RefCell::new(BTreeMap::new()),
  4719	            system_prompt_open_rows: RefCell::new(BTreeSet::new()),
  4720	            process_open_rows: RefCell::new(VecDeque::new()),
  4721	            skill_rows: BTreeMap::new(),
  4722	            sidebar_scroll: ScrollHandle::new(),
  4723	            _central_effects: central_effects,
  4724	            central_engine,
  4725	            workflow_panels: HashMap::new(),
  4726	            session_id: SessionId("local".to_owned()),
  4727	            pending_navigations: Rc::new(RefCell::new(Vec::new())),
  4728	            files_open: false,
  4729	            files_navigator,
  4730	            document_preview,
  4731	            open_target,
  4732	            open_toast,
  4733	            open_toast_source,
  4734	            manual_workspace,
  4735	            file_workspace_key: Some(MANUAL_FILE_WORKSPACE_KEY.to_owned()),
  4736	            file_workspace_generation: 0,
  4737	            workspace,
  4738	            workspace_error,
  4739	            workspace_truncated: false,
  4740	            workspace_status: None,
  4741	            base_entries: Vec::new(),
  4742	            files_query: String::new(),
  4743	            files_search_excluded_paths: default_search_preferences()
  4744	                .rules
  4745	                .into_iter()
  4746	                .filter(|rule| rule.enabled)
  4747	                .map(|rule| rule.path)
  4748	                .collect(),
  4749	            files_search_include_hidden: default_search_preferences().show_hidden,
  4750	            files_search_respect_gitignore: default_search_preferences().respect_gitignore,
  4751	            loaded_dirs: BTreeSet::new(),
  4752	            scan_generation: 0,
  4753	            scan_in_flight: false,
  4754	            scan_pending: false,
  4755	            search_generation: 0,
  4756	            search_in_flight: false,
  4757	            pending_search: None,
  4758	            document_generation: 0,
  4759	            document_in_flight: false,
  4760	            document_poll_in_flight: false,
  4761	            pending_document_load: false,
  4762	            selected_file: None,
  4763	            preview_definitions: builtin_document_previews(),
  4764	            active_preview_id: None,
  4765	            preview_tab: TextTabState::default(),
  4766	            preview_zoom: ZoomPreference::default(),
  4767	            operation: None,
  4768	            operation_focus: cx.focus_handle().tab_index(5).tab_stop(true),
  4769	            file_context_menu: None,
  4770	            open_apps: Vec::new(),
  4771	            open_path_cell,
  4772	            open_execute: execute.clone(),
  4773	            open_report: report.clone(),
  4774	            runtime_handle,
  4775	            shortcut_system,
  4776	            shortcut_reference,
  4777	            shortcut_projection: None,
  4778	            shortcut_settlements: Vec::new(),
  4779	            shortcut_open_requested: false,
  4780	            shortcut_recording_acknowledge: false,
  4781	            shortcut_recording_active: false,
  4782	            shortcut_held: BTreeSet::new(),
  4783	            _shortcut_registry_unsubscribe: shortcut_registry_unsubscribe,
  4784	            _subscriptions: vec![
  4785	                appearance,
  4786	                account_events,
  4787	                notice_events,
  4788	                composer_events,
  4789	                workspace_events,
  4790	                session_rename_events,
  4791	                workspace_dialog_events,
  4792	                archive_confirm_events,
  4793	                workspace_toast_events,
  4794	                runtime_subscription,
  4795	                terminal_shutdown,
  4796	                files_events,
  4797	                files_context_events,
  4798	                document_events,
  4799	                appearance_events,
  4800	                font_events,
  4801	                shortcut_write_events,
  4802	                permission_events,
  4803	                permission_session_events,
  4804	            ],
  4805	        };
  4806	        this.request_permission_catalog(cx);
  4807	        this.start_desktop_carrier_listener(desktop_carrier_slots, cx);
  4808	        let update_status_read = DesktopUpdateBridge::status(this.desktop_update_bridge.as_ref());
  4809	        cx.spawn(async move |entity, cx| {
  4810	            let presentation = update_status_read.await;
  4811	            let _ = entity.update(cx, |this, cx| {
  4812	                this.desktop_update_source.finish_status_read(presentation);
  4813	                this.settings_desktop_update = this.desktop_update_source.view().clone();
  4814	                cx.notify();
  4815	            });
  4816	        })
  4817	        .detach();
  4818	        let channel_read = DesktopChannelBridge::get(this.desktop_channel_bridge.as_ref());
  4819	        cx.spawn(async move |entity, cx| {
  4820	            let state = channel_read.await;
  4821	            let _ = entity.update(cx, |this, cx| {
  4822	                this.settings_desktop_channel.finish_initial_read(state);
  4823	                cx.notify();
  4824	            });
  4825	        })
  4826	        .detach();
  4827	        this.refresh_workspace(cx);
  4828	        this.load_open_apps(cx);
  4829	        this.start_workspace_polling(cx);
  4830	        this.start_host_listener(host_rx, cx);
  4831	        this.start_running_clock(cx);
  4832	        this.start_account_stream(cx);
  4833	        this.host_bridge
  4834	            .spawn_events_stream(this.host_events.clone());
  4835	        let initial_backend_state = this.runtime.read(cx).backend_state.clone();
  4836	        this.apply_backend_state(initial_backend_state, cx);
  4837	        this
  4838	    }
  4839	
  4840	    /// Backend readiness owns the first RPC. The oracle connection layer does
  4841	    /// not probe services before its endpoint exists; doing so produced a sticky
  4842	    /// transport failure and a permanent red disconnected indicator here.
  4843	    fn apply_backend_state(&mut self, state: Option<launch::BackendState>, cx: &mut Context<Self>) {
  4844	        match state {
  4845	            Some(launch::BackendState::Starting) => {
  4846	                if self.host_bridge.backend_error.is_none() {
  4847	                    self.connection_indicator = Some(ConnectionIndicatorState::Connecting);
  4848	                }
  4849	            }
  4850	            Some(launch::BackendState::Ready) => {
  4851	                self.connection_indicator = Some(ConnectionIndicatorState::Connecting);
  4852	                self.request_settings_describe(cx);
  4853	                self.refresh_account_data(cx);
  4854	            }
  4855	            Some(launch::BackendState::Error { message }) => {
  4856	                self.settings_loading = false;
  4857	                self.connection_indicator = Some(ConnectionIndicatorState::Disconnected);
  4858	                self.settings_error = Some(message.clone());
  4859	                self.settings_document.apply_describe(None, Some(message));
  4860	            }
  4861	            None => {
  4862	                if let Some(error) = self.host_bridge.backend_error.clone() {
  4863	                    self.settings_loading = false;
  4864	                    self.connection_indicator = Some(ConnectionIndicatorState::Disconnected);
  4865	                    self.settings_error = Some(error.clone());
  4866	                    self.settings_document.apply_describe(None, Some(error));
  4867	                }
  4868	            }
  4869	        }
  4870	    }
  4871	
  4872	    fn start_running_clock(&mut self, cx: &mut Context<Self>) {
  4873	        cx.spawn(async move |entity, cx| {
  4874	            loop {
  4875	                Timer::after(Duration::from_millis(
  4876	                    dsh_client_ui_chat::units::u126a::running::LIVE_RUN_CLOCK_INTERVAL_MS,
  4877	                ))
  4878	                .await;
  4879	                let _ = entity.update(cx, |this, cx| {
  4880	                    if this.runtime.read(cx).running_turn_start_ms.is_some() {
  4881	                        cx.notify();
  4882	                    }
  4883	                });
  4884	            }
  4885	        })
  4886	        .detach();
  4887	    }
  4888	
  4889	    fn start_desktop_carrier_listener(
  4890	        &mut self,
  4891	        slots: Rc<RefCell<DesktopCarrierSlots>>,
  4892	        cx: &mut Context<Self>,
  4893	    ) {
  4894	        cx.spawn(async move |entity, cx| {
  4895	            loop {
  4896	                if entity.update(cx, |_, _| ()).is_err() {
  4897	                    break;
  4898	                }
  4899	                let (channel, update) = {
  4900	                    let mut slots = slots.borrow_mut();
  4901	                    (slots.channel.take(), slots.update.take())
  4902	                };
  4903	                if channel.is_some() || update.is_some() {
  4904	                    let _ = entity.update(cx, |this, cx| {
  4905	                        if let Some(state) = channel {
  4906	                            this.settings_desktop_channel
  4907	                                .receive_subscription_state(state.clone());
  4908	                            this.desktop_update_bridge
  4909	                                .publish_channel_configuration(&state);
  4910	                        }
  4911	                        if let Some(presentation) = update {
  4912	                            this.desktop_update_source
  4913	                                .receive_presentation(presentation);
  4914	                            this.settings_desktop_update =
  4915	                                this.desktop_update_source.view().clone();
  4916	                        }
  4917	                        cx.notify();
  4918	                    });
  4919	                }
  4920	                Timer::after(Duration::from_millis(50)).await;
  4921	            }
  4922	        })
  4923	        .detach();
  4924	    }
  4925	
  4926	    fn start_host_listener(&mut self, rx: mpsc::Receiver<HostEvent>, cx: &mut Context<Self>) {
  4927	        cx.spawn(async move |entity, cx| {
  4928	            loop {
  4929	                let mut events = Vec::new();
  4930	                while let Ok(event) = rx.try_recv() {
  4931	                    events.push(event);
  4932	                }
  4933	                let _ = entity.update(cx, |this, cx| {
  4934	                    this.drain_remote_connection_clipboard(cx);
  4935	                    if !events.is_empty() {
  4936	                        for event in events {
  4937	                            this.apply_host_event(event, cx);
  4938	                        }
  4939	                        cx.notify();
  4940	                    }
  4941	                });
  4942	                Timer::after(Duration::from_millis(50)).await;
  4943	            }
  4944	        })
  4945	        .detach();
  4946	    }
  4947	
  4948	    fn request_settings_describe(&mut self, cx: &mut Context<Self>) {
  4949	        if self.settings_loading {
  4950	            self.settings_describe_rerun = true;
  4951	            return;
  4952	        }
  4953	        self.settings_loading = true;
  4954	        self.settings_describe_rerun = false;
  4955	        self.settings_describe_generation = self.settings_describe_generation.saturating_add(1);
  4956	        let generation = self.settings_describe_generation;
  4957	        let bridge = self.host_bridge.clone();
  4958	        cx.spawn(async move |entity, cx| {
  4959	            let result = bridge
  4960	                .rpc_local_object("settings/describe", json!({}))
  4961	                .await
  4962	                .map_err(|error| SettingsDescribeFailure {
  4963	                    transport: error.code == "transport/unavailable",
  4964	                    message: HarnessShell::bounded_text(&error.message, 4 * 1024),
  4965	                });
  4966	            let _ = entity.update(cx, |this, cx| {
  4967	                if generation == this.settings_describe_generation {
  4968	                    this.finish_settings_describe(result, cx);
  4969	                } else {
  4970	                    this.settings_loading = false;
  4971	                }
  4972	                if this.settings_describe_rerun {
  4973	                    this.request_settings_describe(cx);
  4974	                }
  4975	                cx.notify();
  4976	            });
  4977	        })
  4978	        .detach();
  4979	    }
  4980	
  4981	    fn finish_settings_describe(
  4982	        &mut self,
  4983	        result: Result<Value, SettingsDescribeFailure>,
  4984	        cx: &mut Context<Self>,
  4985	    ) {
  4986	        self.settings_loading = false;
  4987	        match result {
  4988	            Ok(value) => {
  4989	                self.connection_indicator = None;
  4990	                if Self::wire_json_allowed(&value) {
  4991	                    self.apply_settings_describe(&value, cx);
  4992	                } else {
  4993	                    let error = "settings/describe exceeded the shell memory budget".to_owned();
  4994	                    self.settings_error = Some(error.clone());
  4995	                    if !self.settings_descriptor_ready {
  4996	                        self.permission_descriptor_error = Some(error);
  4997	                    }
  4998	                }
  4999	            }
  5000	            Err(failure) => {
  5001	                // A business refusal from settings is panel state, not proof that the
  5002	                // otherwise Ready backend connection dropped. Only transport failures
  5003	                // own the global disconnected indicator.
  5004	                self.connection_indicator = failure
  5005	                    .transport
  5006	                    .then_some(ConnectionIndicatorState::Disconnected);
  5007	                self.settings_error = Some(failure.message.clone());
  5008	                if !self.settings_descriptor_ready {
  5009	                    self.permission_descriptor_error = Some(failure.message.clone());
  5010	                }
  5011	                self.settings_document
  5012	                    .apply_describe(None, Some(failure.message));
  5013	            }
  5014	        }
  5015	    }
  5016	
  5017	    fn sync_welcome_settings_revision(&self) {
  5018	        let revision = self
  5019	            .settings_values
  5020	            .get("ui-settings-general")
  5021	            .and_then(|namespace| namespace.get("revision"))
  5022	            .and_then(Value::as_u64)
  5023	            .unwrap_or(u64::MAX);
  5024	        self.welcome_settings_revision
  5025	            .store(revision, Ordering::Release);
  5026	    }
  5027	
  5028	    fn accept_settings_namespace(&mut self, value: Value, cx: &mut Context<Self>) {
  5029	        self.settings_describe_generation = self.settings_describe_generation.saturating_add(1);
  5030	        if self.settings_loading {
  5031	            self.settings_describe_rerun = true;
  5032	        }
  5033	        if !self.settings_descriptor_ready {
  5034	            return;
  5035	        }
  5036	        let Some(ns) = value.get("ns").and_then(Value::as_str).map(str::to_owned) else {
  5037	            return;
  5038	        };
  5039	        let Some((new_nodes, new_text)) = Self::wire_json_measure(&value) else {
  5040	            return;
  5041	        };
  5042	        if !self.settings_values.contains_key(&ns) && self.settings_values.len() >= 128 {
  5043	            return;
  5044	        }
  5045	        let mut retained_nodes = 0usize;
  5046	        let mut retained_text = 0usize;
  5047	        for (retained_ns, retained) in &self.settings_values {
  5048	            if retained_ns == &ns {
  5049	                continue;
  5050	            }
  5051	            let Some((nodes, text)) = Self::wire_json_measure(retained) else {
  5052	                return;
  5053	            };
  5054	            retained_nodes = retained_nodes.saturating_add(nodes);
  5055	            retained_text = retained_text.saturating_add(text);
  5056	        }
  5057	        if retained_nodes.saturating_add(new_nodes) > 20_000
  5058	            || retained_text.saturating_add(new_text) > 2 * 1024 * 1024
  5059	        {
  5060	            return;
  5061	        }
  5062	        self.settings_values.insert(ns, value.clone());
  5063	        self.plugin_manager_surface.update(cx, |surface, cx| {
  5064	            surface.accept_settings_namespace(&value, cx);
  5065	        });
  5066	        self.sync_welcome_settings_revision();
  5067	        self.project_permission_picker(cx);
  5068	        self.sync_chat_preference_rows(cx);
  5069	    }
  5070	
  5071	    fn spawn_permission_read(&mut self, read: permission_domain::Read, cx: &mut Context<Self>) {
  5072	        let bridge = self.host_bridge.clone();
  5073	        cx.spawn(async move |entity, cx| {
  5074	            let result = bridge
  5075	                .rpc_local_object("permissionPresets/catalog", json!({}))
  5076	                .await
  5077	                .map_err(|error| {
  5078	                    HarnessShell::bounded_text(
  5079	                        &format!("{}: {}", error.code, error.message),
  5080	                        4 * 1024,
  5081	                    )
  5082	                })
  5083	                .and_then(parse_permission_catalog);
  5084	            let _ = entity.update(cx, |this, cx| {
  5085	                if this.permission_directory.settle(read, result) {
  5086	                    if this.permission_directory.value().is_some() {
  5087	                        this.permission_error = None;
  5088	                    }
  5089	                    this.project_permission_picker(cx);
  5090	                    if this.permission_refresh_after_pending {
  5091	                        this.permission_refresh_after_pending = false;
  5092	                        this.refresh_permission_catalog(cx);
  5093	                    }
  5094	                    cx.notify();
  5095	                }
  5096	            });
  5097	        })
  5098	        .detach();
  5099	    }
  5100	
  5101	    fn request_permission_catalog(&mut self, cx: &mut Context<Self>) {
  5102	        self.permission_refresh_after_pending = false;
  5103	        if let Some(read) = self
  5104	            .permission_directory
  5105	            .connect(Some(self.permission_connection_generation))
  5106	        {
  5107	            self.spawn_permission_read(read, cx);
  5108	        }
  5109	    }
  5110	
  5111	    fn refresh_permission_catalog(&mut self, cx: &mut Context<Self>) {
  5112	        if self.permission_directory.pending() {
  5113	            self.permission_refresh_after_pending = true;
  5114	            return;
  5115	        }
  5116	        if let Some(read) = self.permission_directory.changed() {
  5117	            self.spawn_permission_read(read, cx);
  5118	        }
  5119	    }
  5120	
  5121	    fn project_permission_picker(&mut self, cx: &mut Context<Self>) {
  5122	        let configured = self
  5123	            .setting("permission", "defaultPreset")
  5124	            .and_then(Value::as_str)
  5125	            .map(str::to_owned);
  5126	        let revision = self
  5127	            .settings_values
  5128	            .get("permission")
  5129	            .and_then(|namespace| namespace.get("revision"))
  5130	            .and_then(Value::as_u64)
  5131	            .unwrap_or(0);
  5132	        let catalog = self.permission_directory.value().cloned().or_else(|| {
  5133	            self.permission_directory
  5134	                .failure()
  5135	                .map(|_| permission_domain::Catalog {
  5136	                    session_options: Vec::new(),
  5137	                    default_options: Vec::new(),
  5138	                    default_preset: String::new(),
  5139	                })
  5140	        });
  5141	        let locale = cx.global::<Catalog>().locale();
  5142	        let writable = self.settings_writable;
  5143	        self.permission_picker.update(cx, |picker, cx| {
  5144	            picker.project(
  5145	                catalog,
  5146	                PermissionSurface::Settings {
  5147	                    configured,
  5148	                    revision,
  5149	                    writable,
  5150	                },
  5151	                locale,
  5152	                cx,
  5153	            );
  5154	        });
  5155	    }
  5156	
  5157	    /// Current-session permission projection (`permissions.currentValue` in
  5158	    /// the oracle). Absence means the capability is not composed and the
  5159	    /// composer seat stays empty.
  5160	    fn permission_session_current(&self, cx: &App) -> Option<String> {
  5161	        self.runtime
  5162	            .read(cx)
  5163	            .session
  5164	            .as_ref()?
  5165	            .projections
  5166	            .get("permissions")?
  5167	            .get("currentValue")
  5168	            .and_then(Value::as_str)
  5169	            .map(str::to_owned)
  5170	    }
  5171	
  5172	    fn project_permission_session_picker(&mut self, locked: bool, cx: &mut Context<Self>) {
  5173	        let Some(current) = self.permission_session_current(cx) else {
  5174	            return;
  5175	        };
  5176	        let catalog = self.permission_directory.value().cloned();
  5177	        let locale = cx.global::<Catalog>().locale();
  5178	        self.permission_session_picker.update(cx, |picker, cx| {
  5179	            picker.project(
  5180	                catalog,
  5181	                PermissionSurface::Session {
  5182	                    current,
  5183	                    locked,
  5184	                    compact: false,
  5185	                },
  5186	                locale,
  5187	                cx,
  5188	            );
  5189	        });
  5190	    }
  5191	
  5192	    /// Session picks use the oracle's existing `/permission <preset>` command
  5193	    /// writer rather than the settings mutation path used by the general
  5194	    /// settings row.
  5195	    fn select_session_permission_preset(
  5196	        &mut self,
  5197	        mutation: PermissionMutation,
  5198	        cx: &mut Context<Self>,
  5199	    ) {
  5200	        let Some(session) = self.runtime.read(cx).session.clone() else {
  5201	            self.permission_session_picker.update(cx, |picker, cx| {
  5202	                picker.settle(&mutation, cx);
  5203	            });
  5204	            return;
  5205	        };
  5206	        let picker_entity = self.permission_session_picker.clone();
  5207	        let runtime_entity = self.runtime.clone();
  5208	        cx.spawn(async move |_, cx| {
  5209	            let result = session
  5210	                .command(format!("/permission {}", mutation.preset))
  5211	                .await;
  5212	            let failure = match result {
  5213	                Ok(true) => None,
  5214	                Ok(false) => Some("the host offers no /permission command".to_owned()),
  5215	                Err(error) => Some(format!("{}: {}", error.code, error.message)),
  5216	            };
  5217	            let _ = picker_entity.update(cx, |picker, cx| {
  5218	                picker.settle(&mutation, cx);
  5219	            });
  5220	            if let Some(failure) = failure {
  5221	                let _ = runtime_entity.update(cx, |runtime, cx| {
  5222	                    runtime.error = Some(format!("permission switch failed: {failure}"));
  5223	                    cx.notify();
  5224	                });
  5225	            }
  5226	        })
  5227	        .detach();
  5228	    }
  5229	
  5230	    fn select_permission_preset(&mut self, mutation: PermissionMutation, cx: &mut Context<Self>) {
  5231	        if !self.settings_writable {
  5232	            self.permission_picker.update(cx, |picker, cx| {
  5233	                picker.settle(&mutation, cx);
  5234	            });
  5235	            return;
  5236	        }
  5237	        self.permission_error = None;
  5238	        let args = permission_mutation_args(&mutation);
  5239	        let bridge = self.host_bridge.clone();
  5240	        cx.spawn(async move |entity, cx| {
  5241	            let result = bridge.rpc_local_object("settings/mutate", args).await;
  5242	            let _ = entity.update(cx, |this, cx| {
  5243	                this.permission_picker.update(cx, |picker, cx| {
  5244	                    picker.settle(&mutation, cx);
  5245	                });
  5246	                match result {
  5247	                    Ok(value)
  5248	                        if value.get("ns").and_then(Value::as_str) == Some("permission")
  5249	                            && Self::wire_json_allowed(&value) =>
  5250	                    {
  5251	                        this.permission_error = None;
  5252	                        this.settings_error = None;
  5253	                        this.accept_settings_namespace(value, cx);
  5254	                    }
  5255	                    Ok(value) => {
  5256	                        this.permission_error = Some(if Self::wire_json_allowed(&value) {
  5257	                            "settings/mutate returned the wrong settings namespace".into()
  5258	                        } else {
  5259	                            "settings/mutate exceeded the shell memory budget".into()
  5260	                        });
  5261	                    }
  5262	                    Err(error) => {
  5263	                        this.permission_error =
  5264	                            Some(HarnessShell::bounded_text(&error.message, 4 * 1024));
  5265	                    }
  5266	                }
  5267	                cx.notify();
  5268	            });
  5269	        })
  5270	        .detach();
  5271	    }
  5272	
  5273	    fn wire_json_within_budget(value: &Value, nodes: &mut usize, text: &mut usize) -> bool {
  5274	        const NODE_BUDGET: usize = 20_000;
  5275	        const TEXT_BUDGET: usize = 2 * 1024 * 1024;
  5276	        *nodes = nodes.saturating_add(1);
  5277	        if *nodes > NODE_BUDGET {
  5278	            return false;
  5279	        }
  5280	        match value {
  5281	            Value::String(value) => {
  5282	                *text = text.saturating_add(value.len());
  5283	                *text <= TEXT_BUDGET
  5284	            }
  5285	            Value::Array(values) => values
  5286	                .iter()
  5287	                .all(|value| Self::wire_json_within_budget(value, nodes, text)),
  5288	            Value::Object(object) => object.iter().all(|(key, value)| {
  5289	                *text = text.saturating_add(key.len());
  5290	                *text <= TEXT_BUDGET && Self::wire_json_within_budget(value, nodes, text)
  5291	            }),
  5292	            _ => true,
  5293	        }
  5294	    }
  5295	
  5296	    fn wire_json_allowed(value: &Value) -> bool {
  5297	        Self::wire_json_within_budget(value, &mut 0, &mut 0)
  5298	    }
  5299	
  5300	    fn open_compaction(&mut self, row_seq: u64, summary_seq: u64, cx: &mut Context<Self>) {
  5301	        let (client, sessions, session_id) = {
  5302	            let runtime = self.runtime.read(cx);
  5303	            match (
  5304	                runtime.session_client.clone(),
  5305	                runtime.sessions.clone(),
  5306	                runtime.active_session_id.clone(),
  5307	            ) {
  5308	                (Some(client), Some(sessions), Some(session_id)) => (client, sessions, session_id),
  5309	                _ => return,
  5310	            }
  5311	        };
  5312	        let identity = format!("{}:{row_seq}:{summary_seq}", session_id.as_str());
  5313	        let epoch = {
  5314	            let mut states = self.compaction_interactions.borrow_mut();
  5315	            let state = states
  5316	                .entry(row_seq)
  5317	                .or_insert_with(|| CompactionInteractionState::new(identity.clone()));
  5318	            let retired = state.reset_identity(identity);
  5319	            if let Some(retired) = retired {
  5320	                self.compaction_cancellations
  5321	                    .borrow_mut()
  5322	                    .remove(&(row_seq, retired))
  5323	                    .map(|cancellation| cancellation.cancel());
  5324	            }
  5325	            state.begin(true)
  5326	        };
  5327	        let Some(epoch) = epoch else {
  5328	            return;
  5329	        };
  5330	        let cancellation = CompactionCancellation::default();
  5331	        {
  5332	            let mut cancellations = self.compaction_cancellations.borrow_mut();
  5333	            cancellations.insert((row_seq, epoch), cancellation.clone());
  5334	            while cancellations.len() > 128 {
  5335	                let Some(oldest) = cancellations.keys().next().copied() else {
  5336	                    break;
  5337	                };
  5338	                if let Some(cancellation) = cancellations.remove(&oldest) {
  5339	                    cancellation.cancel();
  5340	                }
  5341	            }
  5342	        }
  5343	        let backend = NativeCompactionBackend {
  5344	            client,
  5345	            sessions,
  5346	            events: self.host_events.clone(),
  5347	        };
  5348	        let events = self.host_events.clone();
  5349	        let locale = cx.global::<Catalog>().locale();
  5350	        let session_id = session_id.to_string();
  5351	        self.host_bridge.runtime.spawn(async move {
  5352	            let failure =
  5353	                open_compaction_summary(&backend, &session_id, summary_seq, cancellation, locale)
  5354	                    .await;
  5355	            let _ = events.send(HostEvent {
  5356	                method: COMPACTION_SETTLED_EVENT,
  5357	                result: Ok(json!({
  5358	                    "rowSeq": row_seq,
  5359	                    "epoch": epoch,
  5360	                    "failure": failure,
  5361	                })),
  5362	            });
  5363	        });
  5364	        cx.notify();
  5365	    }
  5366	
  5367	    fn wire_json_measure(value: &Value) -> Option<(usize, usize)> {
  5368	        let mut nodes = 0usize;
  5369	        let mut text = 0usize;
  5370	        Self::wire_json_within_budget(value, &mut nodes, &mut text).then_some((nodes, text))
  5371	    }
  5372	
  5373	    fn apply_host_event(&mut self, event: HostEvent, cx: &mut Context<Self>) {
  5374	        if event.method == "$events" {
  5375	            if let Ok(value) = event.result {
  5376	                let name = value.get("event").and_then(Value::as_str).unwrap_or("");
  5377	                let args = value.get("args").cloned().unwrap_or(Value::Null);
  5378	                if name.starts_with("plugin-manager/") {
  5379	                    self.plugin_manager_surface.update(cx, |surface, cx| {
  5380	                        surface.host_event(name, &args, cx);
  5381	                    });
  5382	                } else if name == "web/providers-changed" {
  5383	                    self.plugin_manager_surface.update(cx, |surface, cx| {
  5384	                        surface.web_providers_changed(cx);
  5385	                    });
  5386	                } else if name == "credentials/reference-updated" {
  5387	                    let reference = args
  5388	                        .as_array()
  5389	                        .and_then(|args| args.first())
  5390	                        .and_then(Value::as_str)
  5391	                        .or_else(|| args.as_str())
  5392	                        .unwrap_or("")
  5393	                        .to_owned();
  5394	                    self.plugin_manager_surface.update(cx, |surface, cx| {
  5395	                        surface.web_credential_changed(&reference, cx);
  5396	                    });
  5397	                } else if matches!(name, "llm/adapters-updated" | "settings/document-updated") {
  5398	                    self.plugin_manager_surface.update(cx, |surface, cx| {
  5399	                        surface.subagent_catalog_changed(cx);
  5400	                    });
  5401	                }
  5402	            }
  5403	            return;
  5404	        }
  5405	        match event.method {
  5406	            "settings/describe" => self.finish_settings_describe(
  5407	                event.result.map_err(|message| SettingsDescribeFailure {
  5408	                    message,
  5409	                    transport: false,
  5410	                }),
  5411	                cx,
  5412	            ),
  5413	            "settings/mutate" => match event.result {
  5414	                Ok(value) => {
  5415	                    self.settings_error = None;
  5416	                    let previous_performance_mode = self.performance_usage_mode();
  5417	                    if let Some(ns) = value.get("ns").and_then(Value::as_str).map(str::to_owned)
  5418	                        && Self::wire_json_allowed(&value)
  5419	                        && (self.settings_values.contains_key(&ns)
  5420	                            || self.settings_values.len() < 128)
  5421	                    {
  5422	                        self.settings_values.insert(ns.clone(), value.clone());
  5423	                        if ns == "locale" {
  5424	                            self.adopt_locale_preference(cx);
  5425	                        } else if ns == "ui-theme" {
  5426	                            let theme_value = self
  5427	                                .settings_values
  5428	                                .get("ui-theme")
  5429	                                .and_then(|namespace| namespace.get("value"))
  5430	                                .cloned()
  5431	                                .unwrap_or_else(|| json!({}));
  5432	                            if let Ok(section) =
  5433	                                serde_json::from_value::<ThemeSettings>(theme_value)
  5434	                            {
  5435	                                self.theme_runtime.adopt(section);
  5436	                                let snapshot = self.theme_runtime.snapshot();
  5437	                                self.theme_snapshot = snapshot.clone();
  5438	                                self.apply_theme_snapshot(&snapshot, cx);
  5439	                                self.appearance_row.update(cx, |row, cx| row.sync(cx));
  5440	                                self.font_settings_group.update(cx, |row, cx| row.sync(cx));
  5441	                            }
  5442	                        }
  5443	                    }
  5444	                    if previous_performance_mode != self.performance_usage_mode() {
  5445	                        apply_stats_pill_gesture(
  5446	                            &mut self.composer_stats_open,
  5447	                            dsh_client_ui_chat::units::u115a::stats_pills::StatsPillGesture::CloseAll,
  5448	                        );
  5449	                    }
  5450	                    self.accept_settings_namespace(value, cx);
  5451	                }
  5452	                Err(error) => {
  5453	                    self.settings_error = Some(error);
  5454	                    self.request_settings_describe(cx);
  5455	                }
  5456	            },
  5457	            "settings/update" => self.settle_onboarding_write(event.result, cx),
  5458	            "permissionPresets/events-ready" => {
  5459	                self.permission_connection_generation =
  5460	                    self.permission_connection_generation.saturating_add(1);
  5461	                self.request_permission_catalog(cx);
  5462	                self.request_settings_describe(cx);
  5463	            }
  5464	            "permission-presets/catalog-changed" => {
  5465	                self.permission_invalidation_pending
  5466	                    .store(false, Ordering::SeqCst);
  5467	                self.refresh_permission_catalog(cx);
  5468	            }
  5469	            "settings/document-updated" => {
  5470	                self.settings_invalidation_pending
  5471	                    .store(false, Ordering::SeqCst);
  5472	                self.request_settings_describe(cx);
  5473	            }
  5474	            "settings/openSettingsDocument" => {
  5475	                self.settings_document
  5476	                    .finish_open(event.result.err().map(Into::into));
  5477	            }
  5478	            "shell/hostBootProbe" => {
  5479	                if let Ok(value) = event.result {
  5480	                    let release = if value.is_null() {
  5481	                        None
  5482	                    } else {
  5483	                        value
  5484	                            .get("version")
  5485	                            .and_then(Value::as_str)
  5486	                            .map(|version| WebBootRelease {
  5487	                                version: version.to_owned(),
  5488	                                commit: value
  5489	                                    .get("commit")
  5490	                                    .and_then(Value::as_str)
  5491	                                    .map(str::to_owned),
  5492	                            })
  5493	                    };
  5494	                    self.host_release_tracker.observe(release);
  5495	                }
  5496	            }
  5497	            "account/getState"
  5498	            | "account/startSignIn"
  5499	            | "account/cancelSignIn"
  5500	            | "account/signOut" => {
  5501	                let result = event.result;
  5502	                if let Ok(value) = result.clone()
  5503	                    && let Ok(state) = remote::sanitize_account_view(&value)
  5504	                {
  5505	                    self.accept_account_state(state, false, cx);
  5506	                }
  5507	                if event.method != "account/getState" {
  5508	                    self.settle_account_request(event.method, result.map(|_| None), cx);
  5509	                }
  5510	            }
  5511	            "account/getProfile" => {
  5512	                if self.account_detail_generations.get(event.method)
  5513	                    == Some(&self.account_generation)
  5514	                {
  5515	                    self.account_profile = match event.result {
  5516	                        Ok(value) => Self::parse_account_profile(&value),
  5517	                        Err(_) => Some(AccountQuery::Failed),
  5518	                    };
  5519	                    self.refresh_account_ui(cx);
  5520	                }
  5521	            }
  5522	            "account/getBalance" => {
  5523	                if self.account_detail_generations.get(event.method)
  5524	                    == Some(&self.account_generation)
  5525	                {
  5526	                    self.account_balance = match event.result {
  5527	                        Ok(value) => Self::parse_account_balance(&value),
  5528	                        Err(_) => Some(AccountQuery::Failed),
  5529	                    };
  5530	                    self.refresh_account_ui(cx);
  5531	                }
  5532	            }
  5533	            "account/notifications-updated" => {
  5534	                self.sync_notice_stack(cx);
  5535	            }
  5536	            "account/hasRunningAccountTasks" => {
  5537	                let running = event
  5538	                    .result
  5539	                    .as_ref()
  5540	                    .ok()
  5541	                    .and_then(Value::as_bool)
  5542	                    .unwrap_or(false);
  5543	                self.settle_account_request(
  5544	                    event.method,
  5545	                    event.result.map(|_| {
  5546	                        Some(if running {
  5547	                            SignOutImpact::Running
  5548	                        } else {
  5549	                            SignOutImpact::Idle
  5550	                        })
  5551	                    }),
  5552	                    cx,
  5553	                );
  5554	            }
  5555	            "pluginManager/listBundles" => {
  5556	                if let Ok(value) = event.result {
  5557	                    self.plugin_bundles = Some(value);
  5558	                }
  5559	            }
  5560	            _ if event.method == COMPACTION_OPEN_EVENT => {
  5561	                if let Ok(value) = event.result
  5562	                    && let (Some(key), Some(markdown)) = (
  5563	                        value.get("key").and_then(Value::as_str),
  5564	                        value.get("markdown").and_then(Value::as_str),
  5565	                    )
  5566	                {
  5567	                    let key = key.to_owned();
  5568	                    let markdown = markdown.to_owned();
  5569	                    self.right_sidebar.update(cx, |view, cx| {
  5570	                        loop {
  5571	                            let compaction_tabs: Vec<(String, Option<String>)> = view
  5572	                                .controller
  5573	                                .layout
  5574	                                .primary
  5575	                                .tabs
  5576	                                .iter()
  5577	                                .filter(|tab| tab.id == "compaction-summary")
  5578	                                .map(|tab| (occurrence_key(tab), tab.content_key.clone()))
  5579	                                .collect();
  5580	                            if compaction_tabs.len() < MAX_COMPACTION_PREVIEW_TABS {
  5581	                                break;
  5582	                            }
  5583	                            let Some((oldest, _)) = compaction_tabs
  5584	                                .iter()
  5585	                                .find(|(_, content_key)| {
  5586	                                    content_key.as_deref() != Some(key.as_str())
  5587	                                })
  5588	                                .cloned()
  5589	                            else {
  5590	                                break;
  5591	                            };
  5592	                            close_tab(&mut view.controller.layout.primary, &oldest);
  5593	                        }
  5594	                        view.controller.open_content(
  5595	                            "compaction-summary",
  5596	                            Some(markdown),
  5597	                            Some(key),
  5598	                            Some(dsh_client_ui_chat::units::u115a::locale::t(
  5599	                                cx.global::<Catalog>().locale(),
  5600	                                "message.compaction",
  5601	                            )),
  5602	                        );
  5603	                        cx.notify();
  5604	                    });
  5605	                }
  5606	            }
  5607	            _ if event.method == COMPACTION_SETTLED_EVENT => {
  5608	                if let Ok(value) = event.result
  5609	                    && let (Some(row_seq), Some(epoch)) = (
  5610	                        value.get("rowSeq").and_then(Value::as_u64),
  5611	                        value.get("epoch").and_then(Value::as_u64),
  5612	                    )
  5613	                {
  5614	                    let failure = value
  5615	                        .get("failure")
  5616	                        .and_then(Value::as_str)
  5617	                        .map(str::to_owned);
  5618	                    if let Some(state) = self.compaction_interactions.borrow_mut().get_mut(&row_seq)
  5619	                    {
  5620	                        state.finish(epoch, failure);
  5621	                    }
  5622	                    self.compaction_cancellations
  5623	                        .borrow_mut()
  5624	                        .remove(&(row_seq, epoch));
  5625	                }
  5626	            }
  5627	            "agentPresets/list" => {
  5628	                if let Ok(value) = event.result {
  5629	                    self.agent_presets = Some(value);
  5630	                }
  5631	            }
  5632	            "shortcuts/config" => {
  5633	                if let Ok(value) = event.result
  5634	                    && let Ok(snapshot) = serde_json::from_value(value)
  5635	                {
  5636	                    self.shortcut_system.registry.configure(snapshot);
  5637	                }
  5638	            }
  5639	            "shortcuts/open" => {
  5640	                self.shortcut_open_requested = true;
  5641	            }
  5642	            "settings/open-shortcut" => {
  5643	                self.settings_state.open();
  5644	                self.request_settings_describe(cx);
  5645	            }
  5646	            "settings/close-shortcut" => {
  5647	                self.settings_state.close();
  5648	            }
  5649	            "shortcuts/recording" => {
  5650	                if let Ok(value) = event.result
  5651	                    && let Some(active) = value.as_bool()
  5652	                {
  5653	                    cx.clear_key_bindings();
  5654	                    cx.bind_keys(shell_key_bindings(!active));
  5655	                    self.shortcut_recording_active = active;
  5656	                    self.shortcut_held.clear();
  5657	                    self.shortcut_recording_acknowledge |= active;
  5658	                }
  5659	            }
  5660	            "shortcuts/changed" => {}
  5661	            _ => {}
  5662	        }
  5663	    }
  5664	
  5665	    fn apply_settings_describe(&mut self, value: &Value, cx: &mut Context<Self>) {
  5666	        let previous_performance_mode = self.performance_usage_mode();
  5667	        self.settings_error = None;
  5668	        self.permission_descriptor_error = None;
  5669	        self.settings_descriptor_ready = true;
  5670	        self.settings_writable = value
  5671	            .get("writable")
  5672	            .and_then(Value::as_bool)
  5673	            .unwrap_or(false);
  5674	        self.settings_document
  5675	            .apply_describe(value.get("hasDocument").and_then(Value::as_bool), None);
  5676	        let mut namespaces_retained = BTreeMap::new();
  5677	        if let Some(namespaces) = value.get("namespaces").and_then(Value::as_array) {
  5678	            // The describe directory is the complete served-namespace list, so
  5679	            // the served set is replaced rather than accumulated: a namespace
  5680	            // that drops out of the directory ends its `whileServed` lifetime,
  5681	            // exactly as the oracle config-forms mirror disposes its rows.
  5682	            let mut served = BTreeSet::new();
  5683	            for namespace in namespaces.iter().take(128) {
  5684	                if let Some(ns) = namespace.get("ns").and_then(Value::as_str) {
  5685	                    namespaces_retained.insert(ns.to_owned(), namespace.clone());
  5686	                    served.insert(ns.to_owned());
  5687	                }
  5688	            }
  5689	            self.settings_served = served;
  5690	        }
  5691	        let plugin_manager_namespaces: Vec<Value> = namespaces_retained.values().cloned().collect();
  5692	        let plugin_manager_writable = self.settings_writable;
  5693	        self.settings_values = namespaces_retained;
  5694	        self.plugin_manager_surface.update(cx, |surface, cx| {
  5695	            surface.apply_settings_directory(
  5696	                &plugin_manager_namespaces,
  5697	                plugin_manager_writable,
  5698	                cx,
  5699	            );
  5700	        });
  5701	        self.sync_welcome_settings_revision();
  5702	        self.project_permission_picker(cx);
  5703	        if let Some(preference) = self.setting("locale", "preference").and_then(Value::as_str) {
  5704	            if let Some(locale) = Locale::ALL
  5705	                .iter()
  5706	                .copied()
  5707	                .find(|locale| locale.code() == preference)
  5708	            {
  5709	                cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(locale));
  5710	                let lifecycle = self.notification_client.lifecycle.clone();
  5711	                cx.spawn(async move |_, _| locale_changed(&lifecycle, locale.code()).await)
  5712	                    .detach();
  5713	            }
  5714	        }
  5715	        if let Some(preference) = self
  5716	            .setting("ui-theme", "preference")
  5717	            .and_then(Value::as_str)
  5718	        {
  5719	            let preference = match preference {
  5720	                "light" => Some(dsh_ui_prelude::ThemePreference::Light),
  5721	                "dark" => Some(dsh_ui_prelude::ThemePreference::Dark),
  5722	                "system" => Some(dsh_ui_prelude::ThemePreference::System),
  5723	                _ => None,
  5724	            };
  5725	            if let Some(preference) = preference {
  5726	                cx.update_global::<Theme, _>(|theme, _| theme.set_preference(preference));
  5727	            }
  5728	        }
  5729	        self.adopt_locale_preference(cx);
  5730	
  5731	        let theme_value = self
  5732	            .settings_values
  5733	            .get("ui-theme")
  5734	            .and_then(|namespace| namespace.get("value"))
  5735	            .cloned()
  5736	            .unwrap_or_else(|| json!({}));
  5737	        if let Ok(section) = serde_json::from_value::<ThemeSettings>(theme_value) {
  5738	            self.theme_runtime.adopt(section);
  5739	            let snapshot = self.theme_runtime.snapshot();
  5740	            self.theme_snapshot = snapshot.clone();
  5741	            self.apply_theme_snapshot(&snapshot, cx);
  5742	        }
  5743	        let writable = self.settings_writable;
  5744	        self.appearance_row.update(cx, |row, cx| {
  5745	            row.set_writable(writable, cx);
  5746	            row.sync(cx);
  5747	        });
  5748	        self.font_settings_group.update(cx, |row, cx| {
  5749	            row.set_writable(writable, cx);
  5750	            row.sync(cx);
  5751	        });
  5752	        let transcript_mode = TranscriptViewMode::parse_saved(
  5753	            self.setting("ui-chat", "transcriptView")
  5754	                .and_then(Value::as_str),
  5755	            TranscriptViewMode::Standard,
  5756	        );
  5757	        let collapse_timing = self
  5758	            .setting("ui-chat", "collapseTiming")
  5759	            .and_then(Value::as_str)
  5760	            .and_then(CollapseTiming::parse)
  5761	            .unwrap_or_default();
  5762	        let folded_replies = self
  5763	            .setting("ui-chat", "foldedReplies")
  5764	            .and_then(Value::as_str)
  5765	            .and_then(FoldedReplies::parse)
  5766	            .unwrap_or_default();
  5767	        self.transcript_settings.update(cx, |view, cx| {
  5768	            view.mode = transcript_mode;
  5769	            view.collapse_timing = collapse_timing;
  5770	            view.folded_replies = folded_replies;
  5771	            view.width = self.last_viewport;
  5772	            cx.notify();
  5773	        });
  5774	        if let Some(behavior) = self
  5775	            .setting("ui-conversation", "busyEnter")
  5776	            .and_then(Value::as_str)
  5777	        {
  5778	            let behavior = match behavior {
  5779	                "steer" => Some(InputSubmitMode::Steer),
  5780	                "queue" => Some(InputSubmitMode::Queue),
  5781	                _ => None,
  5782	            };
  5783	            if let Some(behavior) = behavior {
  5784	                self.enter_behavior_row.update(cx, |row, cx| {
  5785	                    row.sync(behavior, cx);
  5786	                });
  5787	            }
  5788	        }
  5789	        if let Some(enabled) = self
  5790	            .setting("ui-settings", "enabled")
  5791	            .and_then(Value::as_bool)
  5792	        {
  5793	            self.developer_tools = enabled;
  5794	            self.agent_preset_developer_tools.set(enabled);
  5795	            if !enabled {
  5796	                *self.agent_preset_stage.borrow_mut() = AgentPresetStage::default();
  5797	                let seat = self.agent_preset_seat_controller.clone();
  5798	                cx.spawn(async move |_, _| {
  5799	                    seat.apply().await;
  5800	                })
  5801	                .detach();
  5802	            }
  5803	            self.reconcile_agent_preset_coding_tools(cx);
  5804	        }
  5805	        if let Some(enabled) = self
  5806	            .setting("session-log-deepseek", "enabled")
  5807	            .and_then(Value::as_bool)
  5808	        {
  5809	            self.session_log_upload = enabled;
  5810	        }
  5811	        self.sync_account_onboarding(cx);
  5812	        if let Some(enabled) = self
  5813	            .setting("action-cards", "enabled")
  5814	            .and_then(Value::as_bool)
  5815	        {
  5816	            self.action_cards_enabled = enabled;
  5817	        }
  5818	        let revision = self
  5819	            .settings_values
  5820	            .get("agent-preset-registry")
  5821	            .and_then(|namespace| namespace.get("revision"))
  5822	            .and_then(Value::as_u64);
  5823	        self.agent_preset_form.set(PresetFormSnapshot {
  5824	            status: ConfigFormStatus::Ready,
  5825	            writable: self.settings_writable,
  5826	            revision,
  5827	        });
  5828	        self.reload_agent_preset_surfaces(cx);
  5829	        if previous_performance_mode != self.performance_usage_mode() {
  5830	            apply_stats_pill_gesture(
  5831	                &mut self.composer_stats_open,
  5832	                dsh_client_ui_chat::units::u115a::stats_pills::StatsPillGesture::CloseAll,
  5833	            );
  5834	        }
  5835	        self.sync_chat_preference_rows(cx);
  5836	    }
  5837	
  5838	    fn setting(&self, ns: &str, key: &str) -> Option<&Value> {
  5839	        self.settings_values.get(ns)?.get("value")?.get(key)
  5840	    }
  5841	
  5842	    fn close_stats_popover_on_escape(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
  5843	        if event.keystroke.key == "escape"
  5844	            && self.composer_stats_open != ComposerStatsOpen::default()
  5845	        {
  5846	            self.composer_stats_open = ComposerStatsOpen::default();
  5847	            cx.notify();
  5848	        }
  5849	    }
  5850	
  5851	    fn performance_usage_mode(&self) -> PerformanceUsageMode {
  5852	        match self
  5853	            .setting("ui-chat", "performanceUsage")
  5854	            .and_then(Value::as_str)
  5855	        {
  5856	            Some("compact") => PerformanceUsageMode::Compact,
  5857	            _ => PerformanceUsageMode::Detailed,
  5858	        }
  5859	    }
  5860	
  5861	    /// Mirror the Chat-owned General settings rows from the authoritative Host
  5862	    /// section. GPUI is the desktop composition, so an absent transcript-mode
  5863	    /// preference uses Standard rather than the Web client's Detailed default.
  5864	    fn sync_chat_preference_rows(&mut self, cx: &mut Context<Self>) {
  5865	        let mode = TranscriptViewMode::parse_saved(
  5866	            self.setting("ui-chat", "transcriptView")
  5867	                .and_then(Value::as_str),
  5868	            TranscriptViewMode::Standard,
  5869	        );
  5870	        let timing = self
  5871	            .setting("ui-chat", "collapseTiming")
  5872	            .and_then(Value::as_str)
  5873	            .and_then(CollapseTiming::parse)
  5874	            .unwrap_or_default();
  5875	        let replies = self
  5876	            .setting("ui-chat", "foldedReplies")
  5877	            .and_then(Value::as_str)
  5878	            .and_then(FoldedReplies::parse)
  5879	            .unwrap_or_default();
  5880	        let width = self.last_viewport;
  5881	        self.transcript_settings.update(cx, |row, cx| {
  5882	            row.mode = mode;
  5883	            row.collapse_timing = timing;
  5884	            row.folded_replies = replies;
  5885	            row.width = width;
  5886	            cx.notify();
  5887	        });
  5888	    }
  5889	
  5890	    fn persist_setting(&mut self, ns: &'static str, key: &'static str, value: Value) {
  5891	        self.persist_settings_ops(
  5892	            ns,
  5893	            vec![json!({ "op": "set", "path": [key], "value": value })],
  5894	        );
  5895	    }
  5896	
  5897	    fn persist_settings_ops(&mut self, ns: &'static str, ops: Vec<Value>) {
  5898	        if ops.is_empty() {
  5899	            return;
  5900	        }
  5901	        let revision = self
  5902	            .settings_values
  5903	            .get(ns)
  5904	            .and_then(|namespace| namespace.get("revision"))
  5905	            .and_then(Value::as_u64);
  5906	        let args = settings_mutate_args(ns, Value::Array(ops), revision);
  5907	        self.host_bridge
  5908	            .spawn_rpc_named("settings/mutate", args, self.host_events.clone());
  5909	    }
  5910	
  5911	    fn start_account_stream(&mut self, cx: &mut Context<Self>) {
  5912	        if self.account_watch.is_some() {
  5913	            return;
  5914	        }
  5915	        let Some(backend) = self.host_bridge.backend.clone() else {
  5916	            return;
  5917	        };
  5918	        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
  5919	        self.account_watch = Some(remote::NativeAccountWatch::start(backend, tx));
  5920	        cx.spawn(async move |entity, cx| {
  5921	            while let Some(event) = rx.recv().await {
  5922	                if entity
  5923	                    .update(cx, |this, cx| this.apply_account_stream_event(event, cx))
  5924	                    .is_err()
  5925	                {
  5926	                    break;
  5927	                }
  5928	            }
  5929	        })
  5930	        .detach();
  5931	    }
  5932	
  5933	    fn apply_account_stream_event(
  5934	        &mut self,
  5935	        event: remote::NativeAccountStreamEvent,
  5936	        cx: &mut Context<Self>,
  5937	    ) {
  5938	        match event {
  5939	            remote::NativeAccountStreamEvent::Update {
  5940	                credentials_changed,
  5941	                state,
  5942	            } => {
  5943	                self.accept_account_state(state, credentials_changed, cx);
  5944	            }
  5945	            remote::NativeAccountStreamEvent::Failed => {
  5946	                self.account_stream_failed = true;
  5947	                notification_plugin_disposed(&self.notification_client.lifecycle);
  5948	                self.refresh_account_ui(cx);
  5949	            }
  5950	            remote::NativeAccountStreamEvent::Expired => {
  5951	                self.account_ui
  5952	                    .update(cx, |ui, cx| ui.notify_account(true, cx));
  5953	            }
  5954	        }
  5955	    }
  5956	
  5957	    /// Apply one sanitized Host account frame. Every frame invalidates detail reads,
  5958	    /// exactly as the oracle publication does; signed-in frames then start one
  5959	    /// coalesced replacement read.
  5960	    fn accept_account_state(
  5961	        &mut self,
  5962	        state: Value,
  5963	        credentials_changed: bool,
  5964	        cx: &mut Context<Self>,
  5965	    ) {
  5966	        let previous_status = self
  5967	            .account_state
  5968	            .as_ref()
  5969	            .and_then(|state| state.get("status"))
  5970	            .and_then(Value::as_str)
  5971	            .unwrap_or_default()
  5972	            .to_owned();
  5973	        let previous_phase = self
  5974	            .account_state
  5975	            .as_ref()
  5976	            .and_then(|state| state.get("attempt"))
  5977	            .and_then(|attempt| attempt.get("phase"))
  5978	            .and_then(Value::as_str)
  5979	            .unwrap_or_default()
  5980	            .to_owned();
  5981	        let status = state
  5982	            .get("status")
  5983	            .and_then(Value::as_str)
  5984	            .unwrap_or_default()
  5985	            .to_owned();
  5986	        self.account_state = Some(state);
  5987	        self.account_stream_failed = false;
  5988	        self.account_generation = self.account_generation.wrapping_add(1);
  5989	        self.account_detail_generations.clear();
  5990	        self.account_profile = None;
  5991	        self.account_balance = None;
  5992	        let signed_in = account_notifications::notification_account_signed_in(&status, false);
  5993	        account_ui_changed(
  5994	            &self.notification_client.lifecycle,
  5995	            signed_in,
  5996	            credentials_changed || previous_status != status,
  5997	        );
  5998	        self.refresh_account_ui(cx);
  5999	        self.handle_account_state_side_effects(&previous_status, &previous_phase, cx);
  6000	        self.refresh_account_details(cx);
  6001	    }
  6002	
  6003	    fn handle_account_state_side_effects(
  6004	        &mut self,
  6005	        _previous_status: &str,
  6006	        previous_phase: &str,
  6007	        cx: &mut Context<Self>,
  6008	    ) {
  6009	        let Some(state) = &self.account_state else {
  6010	            return;
  6011	        };
  6012	        let attempt = state.get("attempt").filter(|attempt| !attempt.is_null());
  6013	        if let Some(attempt) = attempt {
  6014	            let id = attempt
  6015	                .get("id")
  6016	                .and_then(Value::as_str)
  6017	                .unwrap_or_default();
  6018	            let phase = attempt.get("phase").and_then(Value::as_str);
  6019	            if phase == Some("waiting-browser")
  6020	                && self.account_opened_attempt.as_deref() != Some(id)
  6021	                && let Some(url) = attempt.get("authorizeUrl").and_then(Value::as_str)
  6022	            {
  6023	                self.account_opened_attempt = Some(id.to_owned());
  6024	                if let Ok(url) = authorize_url_with_theme(url, cx.theme().appearance) {
  6025	                    cx.open_url(&url);
  6026	                }
  6027	            }
  6028	            if matches!(phase, Some("failed" | "expired"))
  6029	                && self.account_returned_attempt.as_deref() != Some(id)
  6030	            {
  6031	                self.account_returned_attempt = Some(id.to_owned());
  6032	                cx.activate(true);
  6033	            }
  6034	            if state.get("status").and_then(Value::as_str) == Some("credential-stored")
  6035	                && phase == Some("succeeded")
  6036	                && previous_phase != "succeeded"
  6037	            {
  6038	                self.host_bridge.spawn_rpc_named(
  6039	                    "session/initializeDefaultModel",
  6040	                    json!({}),
  6041	                    self.host_events.clone(),
  6042	                );
  6043	            }
  6044	        }
  6045	    }
  6046	
  6047	    fn configured_family(normalized: &str, fallback: &str) -> String {
  6048	        let first = normalized
  6049	            .split(',')
  6050	            .next()
  6051	            .map(str::trim)
  6052	            .unwrap_or_default()
  6053	            .trim_matches('"')
  6054	            .trim_matches('\'');
  6055	        if first.is_empty() {
  6056	            fallback.to_owned()
  6057	        } else {
  6058	            first.to_owned()
  6059	        }
  6060	    }
  6061	
  6062	    fn apply_theme_snapshot(&mut self, snapshot: &ThemeSnapshot, cx: &mut Context<Self>) {
  6063	        let text_family = Self::configured_family(
  6064	            snapshot.font_families.get(FontRole::Text),
  6065	            &self.default_text_family,
  6066	        );
  6067	        let code_family = Self::configured_family(
  6068	            snapshot.font_families.get(FontRole::Code),
  6069	            &self.default_code_family,
  6070	        );
  6071	        cx.update_global::<Theme, _>(|theme, _| {
  6072	            theme.set_preference(snapshot.preference);
  6073	            theme.typography.text_family = text_family.into();
  6074	            theme.typography.code_family = code_family.into();
  6075	            theme
  6076	                .typography
  6077	                .set_content_font_size(snapshot.font_sizes.get(FontRole::Text) as f32);
  6078	            theme.typography.code_font_size = snapshot.font_sizes.get(FontRole::Code) as f32;
  6079	        });
  6080	    }
  6081	
  6082	    fn adopt_locale_preference(&self, cx: &mut Context<Self>) {
  6083	        let Some(preference) = self.setting("locale", "preference").and_then(Value::as_str) else {
  6084	            return;
  6085	        };
  6086	        if let Some(locale) = Locale::ALL
  6087	            .iter()
  6088	            .copied()
  6089	            .find(|locale| locale.code() == preference)
  6090	        {
  6091	            cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(locale));
  6092	            let code = locale.code();
  6093	            self.appearance_row
  6094	                .update(cx, |row, cx| row.set_locale(code, cx));
  6095	            self.font_settings_group
  6096	                .update(cx, |row, cx| row.set_locale(code, cx));
  6097	        }
  6098	    }
  6099	
  6100	    fn select_locale(&mut self, locale: Locale, cx: &mut Context<Self>) {
  6101	        cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(locale));
  6102	        let code = locale.code();
  6103	        self.appearance_row
  6104	            .update(cx, |row, cx| row.set_locale(code, cx));
  6105	        self.font_settings_group
  6106	            .update(cx, |row, cx| row.set_locale(code, cx));
  6107	        self.persist_setting("locale", "preference", json!(locale.code()));
  6108	        self.language_menu_open = false;
  6109	        cx.notify();
  6110	    }
  6111	
  6112	    fn persist_theme_delta(&mut self, previous: &ThemeSnapshot, next: &ThemeSnapshot) {
  6113	        let mut ops = Vec::new();
  6114	        if previous.preference != next.preference {
  6115	            ops.push(json!({
  6116	                "op": "set",
  6117	                "path": ["preference"],
  6118	                "value": next.preference.as_str(),
  6119	            }));
  6120	        }
  6121	        for role in FontRole::ALL {
  6122	            let size = next.font_sizes.get(role);
  6123	            if previous.font_sizes.get(role) != size {
  6124	                ops.push(json!({
  6125	                    "op": "set",
  6126	                    "path": [role.spec().field],
  6127	                    "value": size,
  6128	                }));
  6129	            }
  6130	            let family = next.font_families.get(role);
  6131	            if previous.font_families.get(role) != family {
  6132	                ops.push(json!({
  6133	                    "op": "set",
  6134	                    "path": [role.family_field()],
  6135	                    "value": family,
  6136	                }));
  6137	            }
  6138	        }
  6139	        self.persist_settings_ops("ui-theme", ops);
  6140	    }
  6141	
  6142	    fn theme_rows_changed(&mut self, cx: &mut Context<Self>) {
  6143	        let next = self.theme_runtime.snapshot();
  6144	        if next != self.theme_snapshot {
  6145	            self.persist_theme_delta(&self.theme_snapshot.clone(), &next);
  6146	            self.theme_snapshot = next.clone();
  6147	            self.apply_theme_snapshot(&next, cx);
  6148	        }
  6149	        cx.notify();
  6150	    }
  6151	
  6152	    fn account_client_metadata(&self, cx: &App) -> Value {
  6153	        let locale = cx.global::<Catalog>().locale().code();
  6154	        let offset = chrono::Local::now().offset().local_minus_utc();
  6155	        json!({
  6156	            "version": env!("CARGO_PKG_VERSION"),
  6157	            "locale": locale,
  6158	            "timezoneOffsetSeconds": offset,
  6159	        })
  6160	    }
  6161	
  6162	    fn account_signed_in(&self) -> bool {
  6163	        self.account_state
  6164	            .as_ref()
  6165	            .and_then(|state| state.get("status"))
  6166	            .and_then(Value::as_str)
  6167	            == Some("credential-stored")
  6168	    }
  6169	
  6170	    fn refresh_account_data(&mut self, cx: &App) {
  6171	        self.host_bridge
  6172	            .spawn_rpc_named("account/getState", json!({}), self.host_events.clone());
  6173	        self.refresh_account_details(cx);
  6174	    }
  6175	
  6176	    fn refresh_account_details(&mut self, cx: &App) {
  6177	        if !self.account_signed_in() {
  6178	            return;
  6179	        }
  6180	        let client = self.account_client_metadata(cx);
  6181	        let generation = self.account_generation;
  6182	        self.account_detail_generations
  6183	            .insert("account/getProfile", generation);
  6184	        self.account_detail_generations
  6185	            .insert("account/getBalance", generation);
  6186	        self.host_bridge.spawn_rpc_named(
  6187	            "account/getProfile",
  6188	            json!({ "client": client }),
  6189	            self.host_events.clone(),
  6190	        );
  6191	        self.host_bridge.spawn_rpc_named(
  6192	            "account/getBalance",
  6193	            json!({ "client": client }),
  6194	            self.host_events.clone(),
  6195	        );
  6196	    }
  6197	
  6198	    fn refresh_account_ui(&mut self, cx: &mut Context<Self>) {
  6199	        let signed_in = self
  6200	            .account_state
  6201	            .as_ref()
  6202	            .and_then(|state| state.get("status"))
  6203	            .and_then(Value::as_str)
  6204	            == Some("credential-stored");
  6205	        if signed_in && self.settings_account_section.is_none() {
  6206	            self.settings_account_section =
  6207	                Some(register_account_settings_section(&self.settings_sections));
  6208	        } else if !signed_in {
  6209	            self.settings_account_section = None;
  6210	        }
  6211	        let identity = self.account_state.as_ref().and_then(Self::account_identity);
  6212	        let profile = self.account_profile.clone();
  6213	        let balance = self.account_balance.clone();
  6214	        let stream_failed = self.account_stream_failed;
  6215	        self.account_ui.update(cx, |ui, cx| {
  6216	            ui.apply_remote_identity(identity, stream_failed, true, cx);
  6217	            if let Some(profile) = profile {
  6218	                ui.apply_profile(profile, cx);
  6219	            }
  6220	            if let Some(balance) = balance {
  6221	                ui.apply_balance(balance, cx);
  6222	            }
  6223	        });
  6224	    }
  6225	
  6226	    fn sync_notice_stack(&mut self, cx: &mut Context<Self>) {
  6227	        let active = self.notification_client.lifecycle.active();
  6228	        let notices = self.notification_client.notices.snapshot();
  6229	        self.notice_stack.update(cx, |stack, cx| {
  6230	            stack.sync_account_notices(active, &notices, cx);
  6231	        });
  6232	    }
  6233	
  6234	    fn account_identity(state: &Value) -> Option<AccountIdentityUi> {
  6235	        let links = state.get("links")?;
  6236	        let usage = links.get("usageUrl").and_then(Value::as_str)?.to_owned();
  6237	        let top_up = links.get("topUpUrl").and_then(Value::as_str)?.to_owned();
  6238	        let account_url = usage.strip_suffix("/usage").unwrap_or(&usage).to_owned();
  6239	        let signed_in = state.get("status").and_then(Value::as_str) == Some("credential-stored");
  6240	        let attempt = state.get("attempt").and_then(|attempt| {
  6241	            if attempt.is_null() {
  6242	                return None;
  6243	            }
  6244	            let phase = match attempt.get("phase").and_then(Value::as_str)? {
  6245	                "initializing" => AccountPhaseUi::Initializing,
  6246	                "waiting-browser" => AccountPhaseUi::WaitingBrowser,
  6247	                "exchanging" => AccountPhaseUi::Exchanging,
  6248	                "committing" => AccountPhaseUi::Committing,
  6249	                "succeeded" => AccountPhaseUi::Succeeded,
  6250	                "cancelled" => AccountPhaseUi::Cancelled,
  6251	                "expired" => AccountPhaseUi::Expired,
  6252	                _ => AccountPhaseUi::Failed,
  6253	            };
  6254	            Some(dsh_client_ui_settings_account::units::u152b::Attempt {
  6255	                id: SharedString::from(attempt.get("id").and_then(Value::as_str)?.to_owned()),
  6256	                authorize_url: attempt
  6257	                    .get("authorizeUrl")
  6258	                    .and_then(Value::as_str)
  6259	                    .map(|value| SharedString::from(value.to_owned())),
  6260	                phase,
  6261	                no_response: attempt.get("errorCode").and_then(Value::as_str)
  6262	                    == Some("no-response"),
  6263	            })
  6264	        });
  6265	        Some(AccountIdentityUi {
  6266	            signed_in,
  6267	            attempt,
  6268	            usage_url: usage.into(),
  6269	            top_up_url: top_up.into(),
  6270	            account_url: account_url.into(),
  6271	        })
  6272	    }
  6273	
  6274	    fn bounded_text(text: &str, max: usize) -> String {
  6275	        if text.len() <= max {
  6276	            return text.to_owned();
  6277	        }
  6278	        let mut end = max.min(text.len());
  6279	        while !text.is_char_boundary(end) {
  6280	            end -= 1;
  6281	        }
  6282	        format!("{}…", &text[..end])
  6283	    }
  6284	
  6285	    fn account_detail_within_budget(value: &Value, nodes: &mut usize, text: &mut usize) -> bool {
  6286	        *nodes = nodes.saturating_add(1);
  6287	        if *nodes > 512 {
  6288	            return false;
  6289	        }
  6290	        match value {
  6291	            Value::String(value) => {
  6292	                *text = text.saturating_add(value.len());
  6293	                *text <= 65_536
  6294	            }
  6295	            Value::Array(values) => values
  6296	                .iter()
  6297	                .all(|value| Self::account_detail_within_budget(value, nodes, text)),
  6298	            Value::Object(object) => object.iter().all(|(key, value)| {
  6299	                *text = text.saturating_add(key.len());
  6300	                *text <= 65_536 && Self::account_detail_within_budget(value, nodes, text)
  6301	            }),
  6302	            _ => true,
  6303	        }
  6304	    }
  6305	
  6306	    fn account_detail_allowed(value: &Value) -> bool {
  6307	        Self::account_detail_within_budget(value, &mut 0, &mut 0)
  6308	    }
  6309	
  6310	    fn bounded_wire_string(value: Option<&Value>, limit: usize) -> Option<SharedString> {
  6311	        value
  6312	            .and_then(Value::as_str)
  6313	            .filter(|value| value.len() <= limit)
  6314	            .map(|value| SharedString::from(value.to_owned()))
  6315	    }
  6316	
  6317	    fn parse_account_profile(value: &Value) -> Option<AccountQuery<AccountProfileUi>> {
  6318	        if value.is_null() {
  6319	            return None;
  6320	        }
  6321	        if !Self::account_detail_allowed(value) {
  6322	            return Some(AccountQuery::Failed);
  6323	        }
  6324	        Some(
  6325	            if value.get("status").and_then(Value::as_str) == Some("ready") {
  6326	                let profile = value.get("value").cloned().unwrap_or_else(|| json!({}));
  6327	                AccountQuery::Ready(AccountProfileUi {
  6328	                    id: Self::bounded_wire_string(profile.get("id"), 256),
  6329	                    avatar_url: Self::bounded_wire_string(profile.get("avatarUrl"), 4096),
  6330	                    name: Self::bounded_wire_string(profile.get("name"), 512),
  6331	                    contact: Self::bounded_wire_string(profile.get("contact"), 512),
  6332	                })
  6333	            } else {
  6334	                AccountQuery::Failed
  6335	            },
  6336	        )
  6337	    }
  6338	
  6339	    fn parse_wallet(value: &Value) -> Option<AccountWalletUi> {
  6340	        let balance = value.get("balance").and_then(Value::as_str)?;
  6341	        let decimal = balance.len() <= 64
  6342	            && balance.bytes().any(|byte| byte.is_ascii_digit())
  6343	            && balance.bytes().all(|byte| {
  6344	                byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.' | b'e' | b'E')
  6345	            });
  6346	        if !decimal {
  6347	            return None;
  6348	        }
  6349	        Some(AccountWalletUi {
  6350	            balance: balance.to_owned(),
  6351	            cny: value.get("currency").and_then(Value::as_str) == Some("CNY"),
  6352	        })
  6353	    }
  6354	
  6355	    fn parse_wallets(value: Option<&Value>) -> Option<Vec<AccountWalletUi>> {
  6356	        let rows = value?.as_array()?;
  6357	        if rows.len() > 32 {
  6358	            return None;
  6359	        }
  6360	        rows.iter().map(Self::parse_wallet).collect()
  6361	    }
  6362	
  6363	    fn parse_account_balance(value: &Value) -> Option<AccountQuery<AccountBalanceUi>> {
  6364	        if value.is_null() {
  6365	            return None;
  6366	        }
  6367	        if !Self::account_detail_allowed(value) {
  6368	            return Some(AccountQuery::Failed);
  6369	        }
  6370	        Some(
  6371	            if value.get("status").and_then(Value::as_str) == Some("ready") {
  6372	                let Some(purchased) = Self::parse_wallets(value.get("value")) else {
  6373	                    return Some(AccountQuery::Failed);
  6374	                };
  6375	                let Some(granted) = Self::parse_wallets(value.get("bonusWallets")) else {
  6376	                    return Some(AccountQuery::Failed);
  6377	                };
  6378	                AccountQuery::Ready(AccountBalanceUi { purchased, granted })
  6379	            } else {
  6380	                AccountQuery::Failed
  6381	            },
  6382	        )
  6383	    }
  6384	
  6385	    fn settle_account_request(
  6386	        &mut self,
  6387	        method: &'static str,
  6388	        result: Result<Option<SignOutImpact>, String>,
  6389	        cx: &mut Context<Self>,
  6390	    ) {
  6391	        let Some(request) = self.account_requests.remove(method) else {
  6392	            return;
  6393	        };
  6394	        let result = result.map_err(|_| ());
  6395	        self.account_ui.update(cx, |ui, cx| {
  6396	            ui.settle(request, result, cx);
  6397	        });
  6398	    }
  6399	
  6400	    fn spawn_account_write(&mut self, method: &'static str, request: u64, args: Value) {
  6401	        self.account_requests.insert(method, request);
  6402	        self.host_bridge
  6403	            .spawn_rpc_named(method, args, self.host_events.clone());
  6404	    }
  6405	
  6406	    fn handle_account_command(&mut self, command: AccountCommand, cx: &mut Context<Self>) {
  6407	        match command {
  6408	            AccountCommand::RefreshAccount => {
  6409	                self.refresh_account_data(cx);
  6410	                let lifecycle = self.notification_client.lifecycle.clone();
  6411	                cx.spawn(async move |_, _| {
  6412	                    account_ui_refreshed(&lifecycle).await;
  6413	                })
  6414	                .detach();
  6415	            }
  6416	            AccountCommand::RefreshDetails => {
  6417	                self.refresh_account_details(cx);
  6418	            }
  6419	            AccountCommand::Start { request } => {
  6420	                self.account_requests.insert("account/startSignIn", request);
  6421	                let bridge = self.host_bridge.clone();
  6422	                let events = self.host_events.clone();
  6423	                let client = self.account_client_metadata(cx);
  6424	                self.host_bridge.runtime.spawn(async move {
  6425	                    let result = async {
  6426	                        let backend = bridge
  6427	                            .backend
  6428	                            .clone()
  6429	                            .ok_or_else(|| "desktop backend is unavailable".to_owned())?;
  6430	                        let origin = host_origin(&backend).await.map_err(|error| error.message)?;
  6431	                        host_rpc_named(
  6432	                            &backend,
  6433	                            "account/startSignIn",
  6434	                            json!({
  6435	                                "client": client,
  6436	                                "callbackOrigin": origin,
  6437	                                "loginSource": "desktop",
  6438	                            }),
  6439	                        )
  6440	                        .await
  6441	                    }
  6442	                    .await;
  6443	                    let _ = events.send(HostEvent {
  6444	                        method: "account/startSignIn",
  6445	                        result,
  6446	                    });
  6447	                });
  6448	            }
  6449	            AccountCommand::Cancel { request, attempt } => {
  6450	                self.spawn_account_write(
  6451	                    "account/cancelSignIn",
  6452	                    request,
  6453	                    json!({ "attemptId": attempt.as_str() }),
  6454	                );
  6455	            }
  6456	            AccountCommand::CheckRunning { request } => {
  6457	                self.spawn_account_write("account/hasRunningAccountTasks", request, json!({}));
  6458	            }
  6459	            AccountCommand::SignOut { request } => {
  6460	                self.spawn_account_write(
  6461	                    "account/signOut",
  6462	                    request,
  6463	                    json!({ "client": self.account_client_metadata(cx) }),
  6464	                );
  6465	            }
  6466	            AccountCommand::OpenSettings { account } => {
  6467	                self.begin_settings_open(cx);
  6468	                if account {
  6469	                    self.settings_state.select("account".to_owned());
  6470	                    self.refresh_account_data(cx);
  6471	                }
  6472	            }
  6473	            AccountCommand::OpenExternal(url) => {
  6474	                cx.open_url(&url);
  6475	            }
  6476	            AccountCommand::OpenAuthorization { url, .. } => {
  6477	                match authorize_url_with_theme(&url, cx.theme().appearance) {
  6478	                    Ok(url) => cx.open_url(&url),
  6479	                    Err(_) => cx.open_url(&url),
  6480	                }
  6481	            }
  6482	            AccountCommand::CopyAuthorization { attempt, url, .. } => {
  6483	                let copied_url = authorize_url_with_theme(&url, cx.theme().appearance)
  6484	                    .unwrap_or_else(|_| url.to_string());
  6485	                cx.write_to_clipboard(ClipboardItem::new_string(copied_url.clone()));
  6486	                self.account_ui.update(cx, |ui, cx| {
  6487	                    ui.clipboard_result(&attempt, &copied_url, true, cx);
  6488	                });
  6489	            }
  6490	            AccountCommand::UseApiKey { model_onboarding } => {
  6491	                if model_onboarding
  6492	                    && self
  6493	                        .onboarding_mount
  6494	                        .as_ref()
  6495	                        .is_some_and(|mount| mount.id() == "deepseek-official")
  6496	                {
  6497	                    self.onboarding_api_key_requested = true;
  6498	                } else {
  6499	                    self.settings_state.open();
  6500	                    self.settings_state.select("models".to_owned());
  6501	                }
  6502	            }
  6503	            AccountCommand::Contact => {
  6504	                let uid = match &self.account_profile {
  6505	                    Some(AccountQuery::Ready(profile)) => {
  6506	                        profile.id.as_deref().map(|value| value.to_string())
  6507	                    }
  6508	                    _ => None,
  6509	                };
  6510	                let device = format!(
  6511	                    "os={}; arch={}",
  6512	                    std::env::consts::OS,
  6513	                    std::env::consts::ARCH
  6514	                );
  6515	                if let Ok(url) = contact_url(
  6516	                    &ContactConfig::default(),
  6517	                    ContactContext {
  6518	                        uid: uid.as_deref(),
  6519	                        version: Some(env!("CARGO_PKG_VERSION")),
  6520	                        device_info: &device,
  6521	                        width: 0.,
  6522	                        height: 0.,
  6523	                        pixel_ratio: 1.,
  6524	                    },
  6525	                ) {
  6526	                    cx.open_url(&url);
  6527	                }
  6528	            }
  6529	            AccountCommand::SetLoginVisible(visible) => {
  6530	                self.account_ui.update(cx, |ui, cx| {
  6531	                    ui.set_login_visible(visible, cx);
  6532	                });
  6533	            }
  6534	            AccountCommand::Onboarding(change) => {
  6535	                use dsh_client_ui_settings_account::units::u152b as account_ui_model;
  6536	                if matches!(change, account_ui_model::OnboardingChange::Retry) {
  6537	                    self.retry_onboarding_write(cx);
  6538	                } else {
  6539	                    let preferences = match &change {
  6540	                        account_ui_model::OnboardingChange::Complete => {
  6541	                            Some(self.onboarding_completion_preferences("completed"))
  6542	                        }
  6543	                        account_ui_model::OnboardingChange::Skip => {
  6544	                            Some(self.onboarding_completion_preferences("skipped"))
  6545	                        }
  6546	                        _ => None,
  6547	                    };
  6548	                    let patch = match change {
  6549	                        account_ui_model::OnboardingChange::Step(step) => {
  6550	                            json!({"step": match step {
  6551	                                account_ui_model::Step::Welcome => "welcome",
  6552	                                account_ui_model::Step::Credit => "credit",
  6553	                                account_ui_model::Step::Purpose => "purpose",
  6554	                                account_ui_model::Step::Process => "process",
  6555	                                account_ui_model::Step::Done => "done",
  6556	                            }})
  6557	                        }
  6558	                        account_ui_model::OnboardingChange::Purpose(purpose) => {
  6559	                            json!({"purpose": purpose.map(|purpose| match purpose {
  6560	                                account_ui_model::Purpose::Office => "office",
  6561	                                account_ui_model::Purpose::Development => "development",
  6562	                                account_ui_model::Purpose::Both => "both",
  6563	                            })})
  6564	                        }
  6565	                        account_ui_model::OnboardingChange::Process(process) => {
  6566	                            json!({"process": match process {
  6567	                                account_ui_model::Process::Compact => "compact",
  6568	                                account_ui_model::Process::Standard => "standard",
  6569	                                account_ui_model::Process::Detailed => "detailed",
  6570	                            }})
  6571	                        }
  6572	                        account_ui_model::OnboardingChange::Complete => {
  6573	                            self.onboarding_completion_patch("completed")
  6574	                        }
  6575	                        account_ui_model::OnboardingChange::Skip => {
  6576	                            self.onboarding_completion_patch("skipped")
  6577	                        }
  6578	                        account_ui_model::OnboardingChange::Retry => unreachable!(),
  6579	                    };
  6580	                    self.enqueue_onboarding_write(OnboardingWrite { patch, preferences }, cx);
  6581	                }
  6582	            }
  6583	            AccountCommand::AvatarFailed { .. }
  6584	            | AccountCommand::SetModelOnboarding(_)
  6585	            | AccountCommand::OnboardingVisible(_)
  6586	            | AccountCommand::OnboardingWindowActive(_)
  6587	            | AccountCommand::OpenPlatform { .. }
  6588	            | AccountCommand::PlatformBounds { .. }
  6589	            | AccountCommand::ClosePlatform { .. }
  6590	            | AccountCommand::HoldQuota
  6591	            | AccountCommand::ReleaseQuota
  6592	            | AccountCommand::DismissQuota
  6593	            | AccountCommand::Track { .. } => {}
  6594	            AccountCommand::CompleteModelOnboarding => {
  6595	                self.persist_setting("ui-settings-account", "modelOnboarding", json!(false));
  6596	                if self
  6597	                    .onboarding_mount
  6598	                    .as_ref()
  6599	                    .is_some_and(|mount| mount.id() == "deepseek-official")
  6600	                {
  6601	                    self.complete_settings_onboarding("deepseek-official", cx);
  6602	                }
  6603	            }
  6604	        }
  6605	        cx.notify();
  6606	    }
  6607	
  6608	    /// Project the durable onboarding progress, the write pipeline's state and
  6609	    /// the account sign-in fact into the presentation model, mirroring the
  6610	    /// oracle `onboarding-state.ts` derivation the persistence owner publishes.
  6611	    fn sync_account_onboarding(&mut self, cx: &mut Context<Self>) {
  6612	        use dsh_client_ui_settings_account::units::u152b as account_ui_model;
  6613	        let Some(progress) = self.settings_values.get("ui-settings-account").cloned() else {
  6614	            return;
  6615	        };
  6616	        let value = progress.get("value").cloned().unwrap_or_else(|| json!({}));
  6617	        let step = match value.get("step").and_then(Value::as_str) {
  6618	            Some("credit") => account_ui_model::Step::Credit,
  6619	            Some("purpose") => account_ui_model::Step::Purpose,
  6620	            Some("process") => account_ui_model::Step::Process,
  6621	            Some("done") => account_ui_model::Step::Done,
  6622	            _ => account_ui_model::Step::Welcome,
  6623	        };
  6624	        let purpose = match value.get("purpose").and_then(Value::as_str) {
  6625	            Some("office") => Some(account_ui_model::Purpose::Office),
  6626	            Some("development") => Some(account_ui_model::Purpose::Development),
  6627	            Some("both") => Some(account_ui_model::Purpose::Both),
  6628	            _ => None,
  6629	        };
  6630	        let process = match value.get("process").and_then(Value::as_str) {
  6631	            Some("standard") => Some(account_ui_model::Process::Standard),
  6632	            Some("detailed") => Some(account_ui_model::Process::Detailed),
  6633	            Some("compact") => Some(account_ui_model::Process::Compact),
  6634	            _ => None,
  6635	        };
  6636	        let signed_in = self
  6637	            .account_state
  6638	            .as_ref()
  6639	            .and_then(|state| state.get("status"))
  6640	            .and_then(Value::as_str)
  6641	            == Some("credential-stored");
  6642	        let settings_error = self.onboarding_write_failed.is_some();
  6643	        let status = if settings_error {
  6644	            account_ui_model::Status::Error
  6645	        } else if self.onboarding_write_active.is_some() {
  6646	            account_ui_model::Status::Saving
  6647	        } else {
  6648	            account_ui_model::Status::Ready
  6649	        };
  6650	        self.account_ui.update(cx, |ui, cx| {
  6651	            ui.set_onboarding(
  6652	                account_ui_model::Onboarding {
  6653	                    visible: signed_in && step != account_ui_model::Step::Done,
  6654	                    status,
  6655	                    settings_error,
  6656	                    step,
  6657	                    purpose,
  6658	                    process,
  6659	                    credit_funded: false,
  6660	                },
  6661	                cx,
  6662	            );
  6663	        });
  6664	    }
  6665	
  6666	    /// Queue one onboarding persistence write behind any in-flight write, the
  6667	    /// oracle's serialized `updates` chain. Every write carries the complete
  6668	    /// next progress exactly like the oracle's `save`, so a retried or
  6669	    /// superseded write never loses the fields an earlier write edited. The
  6670	    /// base is the latest queued or in-flight write's intended progress, the
  6671	    /// oracle's draft chaining, falling back to the durable value or the fresh
  6672	    /// installation default. A fresh edit abandons the retry evidence of the
  6673	    /// write it supersedes.
  6674	    fn enqueue_onboarding_write(&mut self, mut write: OnboardingWrite, cx: &mut Context<Self>) {
  6675	        self.onboarding_write_failed = None;
  6676	        let base = self
  6677	            .onboarding_write_queue
  6678	            .back()
  6679	            .map(|queued| queued.patch.clone())
  6680	            .or_else(|| {
  6681	                self.onboarding_write_active
  6682	                    .as_ref()
  6683	                    .map(|active| active.patch.clone())
  6684	            })
  6685	            .unwrap_or_else(|| {
  6686	                self.setting("ui-settings-account", "version")
  6687	                    .map(|_| {
  6688	                        self.settings_values
  6689	                            .get("ui-settings-account")
  6690	                            .and_then(|row| row.get("value"))
  6691	                            .cloned()
  6692	                            .unwrap_or_else(|| json!({}))
  6693	                    })
  6694	                    .unwrap_or_else(|| {
  6695	                        json!({
  6696	                            "version": 1,
  6697	                            "step": "welcome",
  6698	                            "purpose": null,
  6699	                            "process": null,
  6700	                            "completion": null,
  6701	                            "usage": "compact",
  6702	                            "developerTools": false,
  6703	                        })
  6704	                    })
  6705	            });
  6706	        let mut merged = base.clone();
  6707	        if let (Some(edits), Some(base)) = (write.patch.as_object(), merged.as_object_mut()) {
  6708	            for (key, value) in edits {
  6709	                base.insert(key.clone(), value.clone());
  6710	            }
  6711	        } else {
  6712	            merged = write.patch.clone();
  6713	        }
  6714	        write.patch = merged;
  6715	        if self.onboarding_write_active.is_some() {
  6716	            self.onboarding_write_queue.push_back(write);
  6717	        } else {
  6718	            self.dispatch_onboarding_write(write, cx);
  6719	        }
  6720	        self.sync_account_onboarding(cx);
  6721	    }
  6722	
  6723	    /// Retry the last refused write with its full preference pipeline, or the
  6724	    /// initial settings read when no write has failed, as the oracle's
  6725	    /// `retry()` does.
  6726	    fn retry_onboarding_write(&mut self, cx: &mut Context<Self>) {
  6727	        if self.onboarding_write_active.is_some() {
  6728	            return;
  6729	        }
  6730	        if let Some(write) = self.onboarding_write_failed.take() {
  6731	            self.dispatch_onboarding_write(write, cx);
  6732	        } else {
  6733	            self.request_settings_describe(cx);
  6734	        }
  6735	        self.sync_account_onboarding(cx);
  6736	    }
  6737	
  6738	    /// Dispatch one write: active preferences first so a refused preference
  6739	    /// write can never leave a falsely completed installation, then the
  6740	    /// revision-checked progress patch. The revision is read at dispatch time
  6741	    /// so queued and retried writes never carry a stale expectation.
  6742	    fn dispatch_onboarding_write(&mut self, write: OnboardingWrite, cx: &mut Context<Self>) {
  6743	        if let Some((process, usage, developer_tools)) = &write.preferences {
  6744	            self.persist_settings_ops(
  6745	                "ui-chat",
  6746	                vec![
  6747	                    json!({"op": "set", "path": ["transcriptView"], "value": process}),
  6748	                    json!({"op": "set", "path": ["performanceUsage"], "value": usage}),
  6749	                ],
  6750	            );
  6751	            self.persist_setting("ui-settings", "enabled", json!(developer_tools));
  6752	        }
  6753	        let revision = self
  6754	            .settings_values
  6755	            .get("ui-settings-account")
  6756	            .and_then(|row| row.get("revision"))
  6757	            .and_then(Value::as_u64);
  6758	        let mut args = json!({ "ns": "ui-settings-account", "patch": write.patch.clone() });
  6759	        if let Some(revision) = revision {
  6760	            args["expectedRevision"] = json!(revision);
  6761	        }
  6762	        self.host_bridge
  6763	            .spawn_rpc_named("settings/update", args, self.host_events.clone());
  6764	        self.onboarding_write_active = Some(write);
  6765	        self.request_settings_describe(cx);
  6766	    }
  6767	
  6768	    /// Settle the in-flight onboarding write. Success clears the retry
  6769	    /// evidence exactly like the oracle's `save` and folds the returned
  6770	    /// namespace view into the shell; refusal keeps the write for `retry()`.
  6771	    /// Either way the serialized chain advances to the next queued write.
  6772	    fn settle_onboarding_write(&mut self, result: Result<Value, String>, cx: &mut Context<Self>) {
  6773	        let write = self.onboarding_write_active.take();
  6774	        match result {
  6775	            Ok(value) => {
  6776	                self.onboarding_write_failed = None;
  6777	                if Self::wire_json_allowed(&value)
  6778	                    && value.get("ns").and_then(Value::as_str) == Some("ui-settings-account")
  6779	                {
  6780	                    self.accept_settings_namespace(value, cx);
  6781	                }
  6782	            }
  6783	            Err(error) => {
  6784	                self.settings_error = Some(error);
  6785	                if let Some(write) = write {
  6786	                    self.onboarding_write_failed = Some(write);
  6787	                }
  6788	                // The dispatch-time describe can settle before the write it
  6789	                // overlaps; reread so the shell never keeps a pre-write value.
  6790	                self.request_settings_describe(cx);
  6791	            }
  6792	        }
  6793	        if self.onboarding_write_active.is_none()
  6794	            && let Some(next) = self.onboarding_write_queue.pop_front()
  6795	        {
  6796	            self.dispatch_onboarding_write(next, cx);
  6797	        }
  6798	        self.sync_account_onboarding(cx);
  6799	    }
  6800	
  6801	    fn onboarding_completion_preferences(&self, outcome: &str) -> (String, String, bool) {
  6802	        let purpose = self
  6803	            .setting("ui-settings-account", "purpose")
  6804	            .and_then(Value::as_str)
  6805	            .map(str::to_owned);
  6806	        let current_process = self
  6807	            .setting("ui-settings-account", "process")
  6808	            .and_then(Value::as_str)
  6809	            .map(str::to_owned);
  6810	        derive_onboarding_completion(outcome, purpose.as_deref(), current_process.as_deref())
  6811	    }
  6812	
  6813	    fn onboarding_completion_patch(&self, outcome: &str) -> Value {
  6814	        let (process, usage, developer_tools) = self.onboarding_completion_preferences(outcome);
  6815	        json!({
  6816	            "step": "done",
  6817	            "completion": outcome,
  6818	            "process": process,
  6819	            "usage": usage,
  6820	            "developerTools": developer_tools,
  6821	        })
  6822	    }
  6823	
  6824	    fn credential_onboarding_automatic(&self) -> bool {
  6825	        self.setting("ui-settings-models", "credentialOnboarding")
  6826	            .and_then(Value::as_bool)
  6827	            .unwrap_or(true)
  6828	    }
  6829	
  6830	    fn mount_settings_onboarding(
  6831	        &mut self,
  6832	        id: &str,
  6833	        explicit: bool,
  6834	        window: &mut Window,
  6835	        cx: &mut Context<Self>,
  6836	    ) -> Option<SettingsOnboardingMount> {
  6837	        match id {
  6838	            "welcome-notice" => {
  6839	                let controller = WelcomeNoticeStore::new(NativeWelcomeSettingsScope::new(
  6840	                    self.host_bridge.clone(),
  6841	                    self.host_events.clone(),
  6842	                ));
  6843	                let platform = Platform::current();
  6844	                let fullscreen = window.is_fullscreen();
  6845	                let shell = cx.weak_entity();
  6846	                let entity = cx.new(|cx| {
  6847	                    WelcomeNotice::new(
  6848	                        controller,
  6849	                        WelcomeOverlay {
  6850	                            frame_overlay_top: px(desktop_shell::views::frame_overlay_top(
  6851	                                platform, fullscreen,
  6852	                            )),
  6853	                            frame_chrome_top: px(desktop_shell::views::frame_chrome_top(
  6854	                                platform, fullscreen,
  6855	                            )),
  6856	                            reduce_motion: false,
  6857	                        },
  6858	                        move |_, cx| {
  6859	                            let _ = shell.update(cx, |this, cx| {
  6860	                                this.complete_settings_onboarding("welcome-notice", cx);
  6861	                            });
  6862	                        },
  6863	                        |error| {
  6864	                            eprintln!("dsh-gpui: preview notice acknowledgement failed: {error}")
  6865	                        },
  6866	                        window,
  6867	                        cx,
  6868	                    )
  6869	                });
  6870	                Some(SettingsOnboardingMount::Welcome { entity })
  6871	            }
  6872	            "deepseek-official" => {
  6873	                let host = Rc::new(NativeCredentialOnboardingHost {
  6874	                    bridge: self.host_bridge.clone(),
  6875	                    store: self.models_store.clone(),
  6876	                    account: self.account_ui.clone(),
  6877	                    use_api_key: self.onboarding_use_api_key.clone(),
  6878	                });
  6879	                let automatic = !explicit && self.credential_onboarding_automatic();
  6880	                let entity = cx
  6881	                    .new(|cx| DeepSeekOnboardingDialog::new(host, automatic, explicit, window, cx));
  6882	                let subscription = cx.subscribe(&entity, |this, _, _: &OnboardingComplete, cx| {
  6883	                    this.complete_settings_onboarding("deepseek-official", cx);
  6884	                });
  6885	                Some(SettingsOnboardingMount::DeepSeek {
  6886	                    entity,
  6887	                    _subscription: subscription,
  6888	                })
  6889	            }
  6890	            _ => None,
  6891	        }
  6892	    }
  6893	
  6894	    fn complete_settings_onboarding(&mut self, id: &str, cx: &mut Context<Self>) {
  6895	        self.settings_state.complete_onboarding(id);
  6896	        if self
  6897	            .onboarding_mount
  6898	            .as_ref()
  6899	            .map(SettingsOnboardingMount::id)
  6900	            == Some(id)
  6901	        {
  6902	            self.onboarding_mount = None;
  6903	        }
  6904	        if id == "deepseek-official" {
  6905	            *self.onboarding_use_api_key.borrow_mut() = None;
  6906	            self.account_ui.update(cx, |ui, cx| {
  6907	                ui.set_model_onboarding(false, cx);
  6908	            });
  6909	        }
  6910	        cx.notify();
  6911	    }
  6912	
  6913	    fn sync_account_model_onboarding(&mut self, active: bool, cx: &mut Context<Self>) {
  6914	        let current = self.account_ui.read(cx).signed_in();
  6915	        let _ = current;
  6916	        self.account_ui.update(cx, |ui, cx| {
  6917	            ui.set_model_onboarding(active, cx);
  6918	        });
  6919	    }
  6920	
  6921	    fn deepseek_onboarding_snapshot(
  6922	        &self,
  6923	    ) -> (
  6924	        dsh_client_ui_settings_models::units::u155b::ModelsStatus,
  6925	        dsh_client_ui_settings_models::units::u155b::OnboardingReadiness,
  6926	        Option<OfficialCredentialTarget>,
  6927	    ) {
  6928	        use dsh_client_ui_settings_models::units::u155b::{
  6929	            ModelsStatus as StepStatus, OnboardingReadiness as StepReadiness,
  6930	        };
  6931	        let state = self.models_store.snapshot();
  6932	        let status = match state.status {
  6933	            ModelsStatus::Idle => StepStatus::Idle,
  6934	            ModelsStatus::Loading => StepStatus::Loading,
  6935	            ModelsStatus::Ready => StepStatus::Ready,
  6936	            ModelsStatus::Error => StepStatus::Error,
  6937	        };
  6938	        let readiness = match models_join::onboarding_readiness(&state) {
  6939	            models_join::OnboardingReadiness::Loading => StepReadiness::Loading,
  6940	            models_join::OnboardingReadiness::AdapterAbsent => StepReadiness::AdapterAbsent,
  6941	            models_join::OnboardingReadiness::ProviderReady => StepReadiness::ProviderReady,
  6942	            models_join::OnboardingReadiness::CredentialMissing => StepReadiness::CredentialMissing,
  6943	            models_join::OnboardingReadiness::Unavailable(reason) => match reason {
  6944	                models_join::OnboardingUnavailability::LoadFailed => StepReadiness::LoadFailed,
  6945	                models_join::OnboardingUnavailability::ProviderInactive => {
  6946	                    StepReadiness::ProviderInactive
  6947	                }
  6948	                models_join::OnboardingUnavailability::CredentialsUnavailable => {
  6949	                    StepReadiness::CredentialsUnavailable
  6950	                }
  6951	                models_join::OnboardingUnavailability::SettingsReadOnly => {
  6952	                    StepReadiness::SettingsReadOnly
  6953	                }
  6954	                models_join::OnboardingUnavailability::CredentialReadOnly => {
  6955	                    StepReadiness::CredentialReadOnly
  6956	                }
  6957	            },
  6958	        };
  6959	        let target = state
  6960	            .rows
  6961	            .iter()
  6962	            .find(|row| {
  6963	                let route = &row.entry.declaration;
  6964	                route.provider == "deepseek-official"
  6965	                    && route.settings_ns == "llm-deepseek"
  6966	                    && route.settings_path.is_empty()
  6967	            })
  6968	            .and_then(|row| {
  6969	                let namespace = state.namespaces.get("llm-deepseek")?;
  6970	                let credential = row.credential.as_ref().or(row.derived_credential.as_ref());
  6971	                let reference = row.api_key_env.clone().unwrap_or_else(|| {
  6972	                    models_join::derive_key_ref(&row.entry.declaration.provider)
  6973	                });
  6974	                Some(OfficialCredentialTarget {
  6975	                    reference,
  6976	                    auth_hints: row
  6977	                        .entry
  6978	                        .declaration
  6979	                        .native_auth
  6980	                        .as_ref()
  6981	                        .map(|auth| auth.env.clone())
  6982	                        .unwrap_or_default(),
  6983	                    saved: credential.and_then(|credential| {
  6984	                        credential.configured.then(|| {
  6985	                            (
  6986	                                credential.masked.clone().unwrap_or_default(),
  6987	                                credential.writable,
  6988	                            )
  6989	                        })
  6990	                    }),
  6991	                    schema_path_resolved: !namespace.schema.is_null(),
  6992	                    retry_failure: None,
  6993	                })
  6994	            });
  6995	        (status, readiness, target)
  6996	    }
  6997	
  6998	    fn coordinate_settings_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
  6999	        let sessions = self.runtime.read(cx).sessions.clone();
  7000	        let onboarding_active = sessions.as_ref().is_some_and(|sessions| {
  7001	            let list = sessions.list_snapshot();
  7002	            let main = list
  7003	                .by_id
  7004	                .values()
  7005	                .find(|summary| summary.retained_by.get("mainView").copied().unwrap_or(0) > 0);
  7006	            settings_shell::blank_hero_onboarding_active(
  7007	                list.phase == api::SessionListPhase::Ready,
  7008	                main.map(|summary| summary.blank),
  7009	            )
  7010	        });
  7011	        let steps = self.settings_onboarding_registry.steps();
  7012	        let step = self
  7013	            .settings_state
  7014	            .coordinate_onboarding(&steps, onboarding_active)
  7015	            .map(|step| {
  7016	                (
  7017	                    step.id.clone(),
  7018	                    self.settings_state.requested_onboarding.is_some(),
  7019	                )
  7020	            });
  7021	        if self.onboarding_api_key_requested {
  7022	            self.onboarding_api_key_requested = false;
  7023	            let callback = self.onboarding_use_api_key.borrow().clone();
  7024	            if let Some(callback) = callback {
  7025	                callback(window, cx);
  7026	            }
  7027	        }
  7028	        match (
  7029	            step,
  7030	            self.onboarding_mount
  7031	                .as_ref()
  7032	                .map(SettingsOnboardingMount::id),
  7033	        ) {
  7034	            (Some((id, _explicit)), Some(mounted)) if mounted == id => {
  7035	                let deepseek_entity = match self.onboarding_mount.as_ref() {
  7036	                    Some(SettingsOnboardingMount::DeepSeek { entity, .. }) => Some(entity.clone()),
  7037	                    _ => None,
  7038	                };
  7039	                if let Some(entity) = deepseek_entity {
  7040	                    let (status, readiness, target) = self.deepseek_onboarding_snapshot();
  7041	                    entity.update(cx, |dialog, cx| {
  7042	                        dialog.update_snapshot(status, readiness, target, window, cx);
  7043	                    });
  7044	                }
  7045	            }
  7046	            (Some((id, explicit)), _) => {
  7047	                self.onboarding_mount = self.mount_settings_onboarding(&id, explicit, window, cx);
  7048	                if id == "deepseek-official" && self.onboarding_mount.is_some() {
  7049	                    self.sync_account_model_onboarding(true, cx);
  7050	                }
  7051	            }
  7052	            (None, _) => {
  7053	                if self
  7054	                    .onboarding_mount
  7055	                    .as_ref()
  7056	                    .is_some_and(|mount| mount.id() == "deepseek-official")
  7057	                {
  7058	                    self.sync_account_model_onboarding(false, cx);
  7059	                }
  7060	                self.onboarding_mount = None;
  7061	                *self.onboarding_use_api_key.borrow_mut() = None;
  7062	            }
  7063	        }
  7064	    }
  7065	
  7066	    fn ensure_models_loaded(&mut self, cx: &mut Context<Self>) {
  7067	        if self.models_store.snapshot().status != ModelsStatus::Idle {
  7068	            return;
  7069	        }
  7070	        let load = self.models_store.load();
  7071	        cx.spawn(async move |this, cx| {
  7072	            load.refresh.await;
  7073	            let _ = load.completion.await;
  7074	            let _ = this.update(cx, |_, cx| cx.notify());
  7075	        })
  7076	        .detach();
  7077	    }
  7078	
  7079	    fn request_section_data(&mut self, section: &str, cx: &mut Context<Self>) {
  7080	        match section {
  7081	            "account" => self.refresh_account_data(cx),
  7082	            "models" => self.ensure_models_loaded(cx),
  7083	            "agent-presets" if self.agent_presets.is_none() => self.host_bridge.spawn_rpc_named(
  7084	                "agentPresets/list",
  7085	                json!({}),
  7086	                self.host_events.clone(),
  7087	            ),
  7088	            "plugins" if self.plugin_bundles.is_none() => self.host_bridge.spawn_rpc_named(
  7089	                "pluginManager/listBundles",
  7090	                json!({}),
  7091	                self.host_events.clone(),
  7092	            ),
  7093	            _ => {}
  7094	        }
  7095	    }
  7096	
  7097	    fn track_product_event(&self, event_name: &'static str, attributes: Value) {
  7098	        let Some(backend) = self.host_bridge.backend.clone() else {
  7099	            return;
  7100	        };
  7101	        let event = json!({
  7102	            "eventName": event_name,
  7103	            "timestamp": chrono::Utc::now().timestamp_millis(),
  7104	            "attributes": attributes,
  7105	        });
  7106	        self.host_bridge.runtime.spawn(async move {
  7107	            // Product analytics is deliberately fire-and-forget: transport failure
  7108	            // must never interrupt or backfill behind the user action.
  7109	            let _ = host_rpc_named(
  7110	                &backend,
  7111	                "productAnalytics/report",
  7112	                json!({ "event": event }),
  7113	            )
  7114	            .await;
  7115	        });
  7116	    }
  7117	
  7118	    fn track_sidebar_menu_click(&self, menu_name: &str, position: &'static str) {
  7119	        self.track_product_event(
  7120	            "sidebar_menu_click",
  7121	            json!({ "menu_name": menu_name, "position": position }),
  7122	        );
  7123	    }
  7124	
  7125	    fn track_more_menu_item_click(&self, action: &'static str) {
  7126	        self.track_product_event(
  7127	            "more_menu_item_click",
  7128	            json!({ "region": "sidebar", "action": action }),
  7129	        );
  7130	    }
  7131	
  7132	    fn first_sidebar_menu_focus(&self) -> FocusHandle {
  7133	        if let Some(panel) = self
  7134	            .sidebar_state
  7135	            .unpinned_panels(&self.sidebar_panels)
  7136	            .first()
  7137	            && let Some(handles) = self.sidebar_more_focus.entries.get(&panel.id)
  7138	        {
  7139	            return handles.row.clone();
  7140	        }
  7141	        if self
  7142	            .sidebar_panels
  7143	            .iter()
  7144	            .any(|panel| panel.id == sidebar_shell::FIXED_PANEL_ID)
  7145	        {
  7146	            self.sidebar_more_focus.browse.clone()
  7147	        } else {
  7148	            self.sidebar_more_focus.create.clone()
  7149	        }
  7150	    }
  7151	
  7152	    fn handle_sidebar_action(
  7153	        &mut self,
  7154	        action: SidebarAction,
  7155	        window: &mut Window,
  7156	        cx: &mut Context<Self>,
  7157	    ) {
  7158	        match action {
  7159	            SidebarAction::ToggleSidebar => {
  7160	                self.sidebar_open = !self.sidebar_open;
  7161	                self.sidebar_state.toggle_collapsed();
  7162	            }
  7163	            SidebarAction::StartSession(_) => self.reset_session(cx),
  7164	            SidebarAction::SelectPanel(id) => {
  7165	                if let Some(entry) = official_entry(&id) {
  7166	                    self.track_sidebar_menu_click(entry.as_str(), "sidebar");
  7167	                }
  7168	                self.sidebar_state.select_panel(id.clone());
  7169	            }
  7170	            SidebarAction::SelectPanelMore(id) => {
  7171	                if let Some(entry) = official_entry(&id) {
  7172	                    self.track_sidebar_menu_click(entry.as_str(), "sidebar_more");
  7173	                }
  7174	                if self.sidebar_panels.iter().any(|panel| panel.id == id) {
  7175	                    self.sidebar_state.select_panel(id);
  7176	                }
  7177	            }
  7178	            SidebarAction::SetPinned { id, pinned } => {
  7179	                self.sidebar_state.pins.set_pinned(&id, pinned);
  7180	            }
  7181	            SidebarAction::ToggleMoreMenu => {
  7182	                self.track_sidebar_menu_click("more", "sidebar");
  7183	                self.sidebar_state.more_open = !self.sidebar_state.more_open;
  7184	                if self.sidebar_state.more_open {
  7185	                    let focus = self.first_sidebar_menu_focus();
  7186	                    window.focus(&focus);
  7187	                }
  7188	            }
  7189	            SidebarAction::DismissMoreMenu => {
  7190	                self.sidebar_state.more_open = false;
  7191	            }
  7192	            SidebarAction::BrowsePlugins => {
  7193	                self.track_more_menu_item_click("browse_plugins");
  7194	                self.sidebar_state
  7195	                    .select_panel(sidebar_shell::FIXED_PANEL_ID);
  7196	            }
  7197	            SidebarAction::CreatePlugin => {
  7198	                self.track_more_menu_item_click("create_plugin");
  7199	                self.start_creator_draft(cx);
  7200	            }
  7201	            _ => {}
  7202	        }
  7203	        cx.notify();
  7204	    }
  7205	
  7206	    fn agent_preset_view_state(
  7207	        state: &dsh_client_ui_agent_preset::units::u154b::AgentPresetSectionState,
  7208	    ) -> dsh_client_ui_agent_preset::units::u154a::model::AgentPresetSectionState {
  7209	        use dsh_client_ui_agent_preset::units::u154a::model as view_model;
  7210	        use dsh_client_ui_agent_preset::units::u154b::section_store::SectionStatus;
  7211	        view_model::AgentPresetSectionState {
  7212	            status: match state.status {
  7213	                SectionStatus::Idle => view_model::RosterStatus::Idle,
  7214	                SectionStatus::Loading => view_model::RosterStatus::Loading,
  7215	                SectionStatus::Ready => view_model::RosterStatus::Ready,
  7216	                SectionStatus::Error => view_model::RosterStatus::Error,
  7217	            },
  7218	            error: state.error.clone(),
  7219	            saving: state.saving,
  7220	            rows: state
  7221	                .rows
  7222	                .iter()
  7223	                .map(|row| view_model::AgentPresetRow {
  7224	                    id: row.id.clone(),
  7225	                    is_default: row.is_default,
  7226	                    name: row.name.clone(),
  7227	                    description: row.description.clone(),
  7228	                    broken: row.broken.clone(),
  7229	                })
  7230	                .collect(),
  7231	            view: state.view.as_ref().map(|view| view_model::PresetView {
  7232	                id: view.id.clone(),
  7233	                title: view.title.clone(),
  7234	                content: view.content.clone(),
  7235	            }),
  7236	        }
  7237	    }
  7238	
  7239	    fn agent_preset_roster_view_state(
  7240	        state: &dsh_client_ui_agent_preset::units::u154b::AgentPresetSettingsState,
  7241	    ) -> dsh_client_ui_agent_preset::units::u154a::model::AgentPresetSettingsState {
  7242	        use dsh_client_ui_agent_preset::units::u154a::model as view_model;
  7243	        use dsh_client_ui_agent_preset::units::u154b::settings_store::RosterStatus;
  7244	        view_model::AgentPresetSettingsState {
  7245	            status: match state.status {
  7246	                RosterStatus::Idle => view_model::RosterStatus::Idle,
  7247	                RosterStatus::Loading => view_model::RosterStatus::Loading,
  7248	                RosterStatus::Ready => view_model::RosterStatus::Ready,
  7249	                RosterStatus::Error => view_model::RosterStatus::Error,
  7250	                RosterStatus::Unavailable => view_model::RosterStatus::Unavailable,
  7251	            },
  7252	            options: state
  7253	                .options
  7254	                .iter()
  7255	                .map(|option| view_model::AgentPresetOption {
  7256	                    id: option.id.clone(),
  7257	                    name: option.name.clone(),
  7258	                    description: option.description.clone(),
  7259	                })
  7260	                .collect(),
  7261	            error: state.error.clone(),
  7262	        }
  7263	    }
  7264	
  7265	    fn agent_preset_seat_view_state(
  7266	        state: &dsh_client_ui_agent_preset::units::u154b::AgentPresetSeatState,
  7267	    ) -> dsh_client_ui_agent_preset::units::u154a::model::AgentPresetSeatState {
  7268	        use dsh_client_ui_agent_preset::units::u154a::model as view_model;
  7269	        use dsh_client_ui_agent_preset::units::u154b::seat_store::SeatError;
  7270	        view_model::AgentPresetSeatState {
  7271	            options: state
  7272	                .options
  7273	                .iter()
  7274	                .map(|option| view_model::AgentPresetOption {
  7275	                    id: option.id.clone(),
  7276	                    name: option.name.clone(),
  7277	                    description: option.description.clone(),
  7278	                })
  7279	                .collect(),
  7280	            current: state.current.clone(),
  7281	            error: state.error.as_ref().map(|error| match error {
  7282	                SeatError::Message(message) => view_model::SeatError::Message(message.clone()),
  7283	                SeatError::Refusal(refusal) => view_model::SeatError::Refused {
  7284	                    preset: view_model::AgentPresetOption {
  7285	                        id: refusal.preset.id.clone(),
  7286	                        name: refusal.preset.name.clone(),
  7287	                        description: refusal.preset.description.clone(),
  7288	                    },
  7289	                    reason: refusal.reason.clone(),
  7290	                },
  7291	            }),
  7292	            busy: state.busy,
  7293	            introduce: state.introduce,
  7294	        }
  7295	    }
  7296	
  7297	    /// Publish the active session shape consumed by the seat and ask the seat to
  7298	    /// settle a staged preset when the shape changes (the session-list subscription
  7299	    /// in the oracle). The cell is one small summary, not a transcript/cache copy.
  7300	    fn sync_agent_preset_current_session(&self, cx: &mut Context<Self>) -> Option<SeatSession> {
  7301	        let next = {
  7302	            let runtime = self.runtime.read(cx);
  7303	            runtime
  7304	                .sessions
  7305	                .as_ref()
  7306	                .zip(runtime.active_session_id.as_ref())
  7307	                .and_then(|(sessions, id)| {
  7308	                    let summary = sessions.list_snapshot().by_id.get(id)?.clone();
  7309	                    Some(SeatSession {
  7310	                        id: dsh_client_ui_agent_preset::units::u154b::SessionId(
  7311	                            id.as_str().to_owned(),
  7312	                        ),
  7313	                        blank: summary.blank,
  7314	                        agent_preset: summary
  7315	                            .projection_values
  7316	                            .as_ref()
  7317	                            .and_then(|values| values.get("agentPreset"))
  7318	                            .and_then(Value::as_str)
  7319	                            .map(str::to_owned),
  7320	                    })
  7321	                })
  7322	        };
  7323	        if self.agent_preset_current_session.borrow().as_ref() != next.as_ref() {
  7324	            *self.agent_preset_current_session.borrow_mut() = next.clone();
  7325	            let seat = self.agent_preset_seat_controller.clone();
  7326	            cx.spawn(async move |_, _| {
  7327	                seat.apply().await;
  7328	            })
  7329	            .detach();
  7330	        }
  7331	        next
  7332	    }
  7333	
  7334	    /// Coalesce Coding Tools reconciliation exactly as the oracle's request
  7335	    /// counter does: overlapping invalidations settle one in-flight pass, then
  7336	    /// rerun once when the latest values changed underneath it.
  7337	    fn reconcile_agent_preset_coding_tools(&self, cx: &mut Context<Self>) {
  7338	        self.agent_preset_reconcile_requested.set(
  7339	            self.agent_preset_reconcile_requested
  7340	                .get()
  7341	                .saturating_add(1),
  7342	        );
  7343	        if self.agent_preset_reconcile_running.replace(true) {
  7344	            return;
  7345	        }
  7346	        let section = self.agent_preset_section_controller.clone();
  7347	        let developer_tools = self.agent_preset_developer_tools.clone();
  7348	        let requested = self.agent_preset_reconcile_requested.clone();
  7349	        let running = self.agent_preset_reconcile_running.clone();
  7350	        let form = self.agent_preset_form.clone();
  7351	        let seat = self.agent_preset_seat_controller.clone();
  7352	        let roster = self.agent_preset_roster_controller.clone();
  7353	        let should_reset = move || !*developer_tools.snapshot();
  7354	        cx.spawn(async move |_, _| {
  7355	            loop {
  7356	                let generation = requested.get();
  7357	                let revision = form.snapshot().revision;
  7358	                section.reconcile_coding_tools(&should_reset).await;
  7359	                if form.snapshot().revision != revision {
  7360	                    seat.load().await;
  7361	                    roster.load().await;
  7362	                }
  7363	                if requested.get() == generation {
  7364	                    break;
  7365	                }
  7366	            }
  7367	            running.set(false);
  7368	        })
  7369	        .detach();
  7370	    }
  7371	
  7372	    /// Re-read the live roster after a reconnect/settings invalidation. Loads are
  7373	    /// coalesced inside their controllers; the section is refreshed only after it
  7374	    /// has been shown, matching the oracle's idle-surface rule.
  7375	    fn reload_agent_preset_surfaces(&self, cx: &mut Context<Self>) {
  7376	        let roster = self.agent_preset_roster_controller.clone();
  7377	        cx.spawn(async move |_, _| roster.load().await).detach();
  7378	        if self
  7379	            .agent_preset_section_controller
  7380	            .store()
  7381	            .snapshot()
  7382	            .status
  7383	            != dsh_client_ui_agent_preset::units::u154b::section_store::SectionStatus::Idle
  7384	        {
  7385	            let section = self.agent_preset_section_controller.clone();
  7386	            cx.spawn(async move |_, _| section.load().await).detach();
  7387	        }
  7388	        let seat = self.agent_preset_seat_controller.clone();
  7389	        cx.spawn(async move |_, _| seat.load().await).detach();
  7390	        self.reconcile_agent_preset_coding_tools(cx);
  7391	    }
  7392	
  7393	    fn unmount_agent_preset_section(&mut self, window: &mut Window, cx: &mut Context<Self>) {
  7394	        self.agent_preset_section.update(cx, |view, cx| {
  7395	            view.unmount(window, cx);
  7396	        });
  7397	    }
  7398	
  7399	    fn handle_settings_gesture(
  7400	        &mut self,
  7401	        gesture: settings_shell::Gesture,
  7402	        window: &mut Window,
  7403	        cx: &mut Context<Self>,
  7404	    ) {
  7405	        use settings_shell::Gesture as G;
  7406	        match gesture {
  7407	            G::Open => {
  7408	                self.settings_state.open();
  7409	                self.ensure_remote_connection_probe(cx);
  7410	                self.request_settings_describe(cx);
  7411	            }
  7412	            G::Close => {
  7413	                self.unmount_agent_preset_section(window, cx);
  7414	                if self.settings_state.active_id.as_deref() == Some("remote-connection") {
  7415	                    self.leave_remote_connection_settings();
  7416	                }
  7417	                self.desktop_channel_menu_open = false;
  7418	                self.settings_state.close();
  7419	            }
  7420	            G::SelectSection(id) => {
  7421	                if id == "plugins" {
  7422	                    // The Plugins entry owns no settings page: selecting it closes
  7423	                    // Settings and opens the Plugins panel, matching the oracle's
  7424	                    // PluginsSettingsLink navigation contract.
  7425	                    self.unmount_agent_preset_section(window, cx);
  7426	                    self.settings_state.close();
  7427	                    self.sidebar_open = true;
  7428	                    self.sidebar_state.collapsed = false;
  7429	                    self.sidebar_state.select_panel("plugins");
  7430	                } else {
  7431	                    if self.settings_state.active_id.as_deref() == Some("agent-presets")
  7432	                        && id != "agent-presets"
  7433	                    {
  7434	                        self.unmount_agent_preset_section(window, cx);
  7435	                    }
  7436	                    if self.settings_state.active_id.as_deref() == Some("remote-connection")
  7437	                        && id != "remote-connection"
  7438	                    {
  7439	                        self.leave_remote_connection_settings();
  7440	                    }
  7441	                    self.settings_state.select(id.clone());
  7442	                    if id == "remote-connection" {
  7443	                        self.activate_remote_connection_settings(cx);
  7444	                    }
  7445	                    self.request_section_data(&id, cx);
  7446	                }
  7447	            }
  7448	            G::OpenSection(id) => {
  7449	                self.settings_state.open();
  7450	                self.ensure_remote_connection_probe(cx);
  7451	                self.settings_state.select(id.clone());
  7452	                if id == "remote-connection" {
  7453	                    self.activate_remote_connection_settings(cx);
  7454	                }
  7455	                self.request_section_data(&id, cx);
  7456	            }
  7457	            G::OpenOnboarding(id) => {
  7458	                self.unmount_agent_preset_section(window, cx);
  7459	                self.settings_state.request_onboarding(id);
  7460	            }
  7461	            G::OpenSettingsDocument => {
  7462	                if self.settings_document.begin_open() {
  7463	                    self.host_bridge.spawn_rpc_named(
  7464	                        "settings/openSettingsDocument",
  7465	                        json!({}),
  7466	                        self.host_events.clone(),
  7467	                    );
  7468	                }
  7469	            }
  7470	            G::ToggleDeveloperTools(enabled) => {
  7471	                self.developer_tools = enabled;
  7472	                self.agent_preset_developer_tools.set(enabled);
  7473	                if !enabled {
  7474	                    *self.agent_preset_stage.borrow_mut() = AgentPresetStage::default();
  7475	                    let seat = self.agent_preset_seat_controller.clone();
  7476	                    cx.spawn(async move |_, _| {
  7477	                        seat.apply().await;
  7478	                    })
  7479	                    .detach();
  7480	                }
  7481	                self.reconcile_agent_preset_coding_tools(cx);
  7482	                self.persist_setting("ui-settings", "enabled", json!(enabled));
  7483	            }
  7484	            G::SelectDesktopChannel(channel) => {
  7485	                self.desktop_channel_menu_open = false;
  7486	                if let Some(revision) = self.settings_desktop_channel.begin_select(channel) {
  7487	                    let bridge = self.desktop_channel_bridge.clone();
  7488	                    cx.spawn(async move |entity, cx| {
  7489	                        let result = DesktopChannelBridge::set(bridge.as_ref(), channel).await;
  7490	                        let _ = entity.update(cx, |this, cx| {
  7491	                            this.settings_desktop_channel
  7492	                                .finish_select(revision, Some(result));
  7493	                            cx.notify();
  7494	                        });
  7495	                    })
  7496	                    .detach();
  7497	                }
  7498	            }
  7499	            G::ToggleDesktopChannelMenu => {
  7500	                self.desktop_channel_menu_open = !self.desktop_channel_menu_open;
  7501	            }
  7502	            G::DismissChannelNotice(sequence) => {
  7503	                self.settings_desktop_channel.dismiss_notice(sequence);
  7504	            }
  7505	            G::OpenDesktopUpdate => {
  7506	                if let Some(operation) = self.desktop_update_source.begin_open() {
  7507	                    self.settings_desktop_update = self.desktop_update_source.view().clone();
  7508	                    let bridge = self.desktop_update_bridge.clone();
  7509	                    cx.spawn(async move |entity, cx| {
  7510	                        let opened = bridge.open_result().await;
  7511	                        let _ = entity.update(cx, |this, cx| {
  7512	                            this.desktop_update_source.finish_open(operation, !opened);
  7513	                            this.settings_desktop_update =
  7514	                                this.desktop_update_source.view().clone();
  7515	                            cx.notify();
  7516	                        });
  7517	                    })
  7518	                    .detach();
  7519	                }
  7520	            }
  7521	            G::Reconnect => {
  7522	                self.connection_indicator = Some(ConnectionIndicatorState::Connecting);
  7523	                self.reload_agent_preset_surfaces(cx);
  7524	                self.request_settings_describe(cx);
  7525	            }
  7526	            G::DismissReleasePrompt => {
  7527	                self.host_release_tracker.dismiss();
  7528	            }
  7529	            G::ReloadPage => {
  7530	                self.host_release_tracker.dismiss();
  7531	                spawn_relaunch_trampoline();
  7532	                cx.dispatch_action(&Quit);
  7533	            }
  7534	        }
  7535	        cx.notify();
  7536	    }
  7537	
  7538	    fn shortcut_modal(&self, cx: &App) -> Option<String> {
  7539	        if self.account_ui.read(cx).overlay_blocks_shell() {
  7540	            return Some("other".to_owned());
  7541	        }
  7542	        self.settings_state.open.then(|| "settings".to_owned())
  7543	    }
  7544	
  7545	    fn shortcut_region(&self, window: &Window, cx: &App) -> ShortcutRegion {
  7546	        if self.terminal_focus.contains_focused(window, cx) {
  7547	            return ShortcutRegion::Terminal;
  7548	        }
  7549	        let composer_focus = self.composer.read(cx).editor().read(cx).focus_handle(cx);
  7550	        if composer_focus.contains_focused(window, cx)
  7551	            || self.operation_focus.contains_focused(window, cx)
  7552	        {
  7553	            return ShortcutRegion::Editable;
  7554	        }
  7555	        ShortcutRegion::Page
  7556	    }
  7557	
  7558	    fn shortcut_context(
  7559	        &self,
  7560	        source: ShortcutSource,
  7561	        window: &Window,
  7562	        cx: &App,
  7563	    ) -> ShortcutContext {
  7564	        ShortcutContext {
  7565	            source: Some(source),
  7566	            region: self.shortcut_region(window, cx),
  7567	            modal: self.shortcut_modal(cx),
  7568	            target: None,
  7569	        }
  7570	    }
  7571	
  7572	    fn shortcut_key_down(
  7573	        &mut self,
  7574	        event: &KeyDownEvent,
  7575	        window: &mut Window,
  7576	        cx: &mut Context<Self>,
  7577	    ) {
  7578	        let identity = gpui_key_identity(&event.keystroke);
  7579	        if self.shortcut_recording_active
  7580	            || identity.code.is_empty()
  7581	            || identity.composition
  7582	            || identity.alt_graph
  7583	        {
  7584	            return;
  7585	        }
  7586	        if matches!(
  7587	            identity.code.as_str(),
  7588	            "ControlLeft"
  7589	                | "ControlRight"
  7590	                | "AltLeft"
  7591	                | "AltRight"
  7592	                | "ShiftLeft"
  7593	                | "ShiftRight"
  7594	                | "MetaLeft"
  7595	                | "MetaRight"
  7596	        ) {
  7597	            return;
  7598	        }
  7599	        if !event.is_held {
  7600	            self.shortcut_held.insert(identity.code.clone());
  7601	        }
  7602	        let second_code = self
  7603	            .shortcut_held
  7604	            .iter()
  7605	            .find(|code| code.as_str() != identity.code)
  7606	            .cloned();
  7607	        let modifiers = event.keystroke.modifiers;
  7608	        let gesture = gesture_from_native_input(
  7609	            identity.code,
  7610	            second_code,
  7611	            modifiers.control,
  7612	            modifiers.alt,
  7613	            modifiers.shift,
  7614	            modifiers.platform,
  7615	            event.is_held,
  7616	        );
  7617	        let context = self.shortcut_context(ShortcutSource::Keyboard, window, cx);
  7618	        let mut consumed = false;
  7619	        let dispatch = self
  7620	            .shortcut_system
  7621	            .registry
  7622	            .dispatch(&gesture, &context, || consumed = true);
  7623	        if consumed || !matches!(dispatch, ShortcutDispatch::Pass) {
  7624	            cx.stop_propagation();
  7625	        }
  7626	    }
  7627	
  7628	    fn shortcut_key_up(&mut self, event: &KeyUpEvent, _: &mut Window, _: &mut Context<Self>) {
  7629	        let identity = gpui_key_identity(&event.keystroke);
  7630	        self.shortcut_held.remove(&identity.code);
  7631	        if identity.code == "MetaLeft" || identity.code == "MetaRight" {
  7632	            self.shortcut_held.clear();
  7633	        }
  7634	    }
  7635	
  7636	    fn sync_shortcut_catalog_locale(&mut self, cx: &App) {
  7637	        let locale = cx.global::<Catalog>().locale();
  7638	        let copy_locale = self
  7639	            .shortcut_system
  7640	            .copy
  7641	            .read()
  7642	            .expect("shortcut copy catalog poisoned")
  7643	            .locale();
  7644	        if copy_locale != locale {
  7645	            self.shortcut_system
  7646	                .copy
  7647	                .write()
  7648	                .expect("shortcut copy catalog poisoned")
  7649	                .set_locale(locale);
  7650	            self.shortcut_system.registry.refresh_labels(None);
  7651	        }
  7652	    }
  7653	
  7654	    fn settings_shortcut(&self) -> SettingsShortcutPresentation {
  7655	        self.shortcut_system
  7656	            .registry
  7657	            .catalog()
  7658	            .into_iter()
  7659	            .find(|row| row.id.0.as_str() == "settings.open")
  7660	            .map(|row| SettingsShortcutPresentation {
  7661	                keys: row.keys,
  7662	                aria: row.aria,
  7663	            })
  7664	            .unwrap_or_else(|| settings_open_shortcut(Platform::current()))
  7665	    }
  7666	
  7667	    fn open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
  7668	        let context = self.shortcut_context(ShortcutSource::Menu, window, cx);
  7669	        self.shortcut_system
  7670	            .registry
  7671	            .invoke(&ShortcutCommandId::from("settings.open"), &context);
  7672	    }
  7673	
  7674	    fn open_shortcut_reference(&mut self, window: &mut Window, cx: &mut Context<Self>) {
  7675	        self.shortcut_reference.update(cx, |reference, cx| {
  7676	            reference.show(window, cx);
  7677	        });
  7678	    }
  7679	
  7680	    fn shortcut_write_revision(write: &ShortcutWrite) -> u64 {
  7681	        match write {
  7682	            ShortcutWrite::Set { revision, .. }
  7683	            | ShortcutWrite::Reset { revision, .. }
  7684	            | ShortcutWrite::ResetAll { revision } => *revision,
  7685	        }
  7686	    }
  7687	
  7688	    fn handle_shortcut_write(&mut self, write: ShortcutWrite, cx: &mut Context<Self>) {
  7689	        let config = self.shortcut_system.registry.config();
  7690	        if config.sequence != Self::shortcut_write_revision(&write) {
  7691	            self.shortcut_settlements
  7692	                .push((write, shortcut_ui::SaveResult::Stale));
  7693	            cx.notify();
  7694	            return;
  7695	        }
  7696	        let edit = shortcuts::edit_for_write(&write);
  7697	        let revision = config.revision.clone();
  7698	        let persistence = Arc::clone(&self.shortcut_system.persistence);
  7699	        let handle = self.runtime_handle.clone();
  7700	        cx.spawn(async move |this, cx| {
  7701	            let (tx, rx) = tokio::sync::oneshot::channel();
  7702	            handle.spawn(async move {
  7703	                let result = persistence.edit(edit, &revision).await;
  7704	                let _ = tx.send(result);
  7705	            });
  7706	            if let Ok(result) = rx.await {
  7707	                let result = shortcuts::save_result(result);
  7708	                let _ = this.update(cx, |this, cx| {
  7709	                    this.shortcut_settlements.push((write, result));
  7710	                    cx.notify();
  7711	                });
  7712	            }
  7713	        })
  7714	        .detach();
  7715	    }
  7716	
  7717	    fn sync_shortcut_reference(&mut self, window: &mut Window, cx: &mut Context<Self>) {
  7718	        let locale = cx.global::<Catalog>().locale();
  7719	        let copy_locale = self
  7720	            .shortcut_system
  7721	            .copy
  7722	            .read()
  7723	            .expect("shortcut copy catalog poisoned")
  7724	            .locale();
  7725	        if copy_locale != locale {
  7726	            self.shortcut_system
  7727	                .copy
  7728	                .write()
  7729	                .expect("shortcut copy catalog poisoned")
  7730	                .set_locale(locale);
  7731	            self.shortcut_system.registry.refresh_labels(None);
  7732	        }
  7733	        if self.shortcut_recording_acknowledge {
  7734	            self.shortcut_recording_acknowledge = false;
  7735	            self.shortcut_reference.update(cx, |reference, cx| {
  7736	                reference.recording_acknowledged(true, window, cx);
  7737	            });
  7738	        }
  7739	        if self.shortcut_open_requested {
  7740	            self.shortcut_open_requested = false;
  7741	            self.open_shortcut_reference(window, cx);
  7742	        }
  7743	        let snapshot = shortcuts::snapshot(&self.shortcut_system.registry);
  7744	        let fingerprint = shortcuts::fingerprint(&snapshot, locale);
  7745	        if self.shortcut_projection != Some(fingerprint) {
  7746	            self.shortcut_projection = Some(fingerprint);
  7747	            self.shortcut_reference.update(cx, |reference, cx| {
  7748	                reference.project(snapshot, locale, window, cx);
  7749	            });
  7750	        }
  7751	        let settlements = std::mem::take(&mut self.shortcut_settlements);
  7752	        for (write, result) in settlements {
  7753	            self.shortcut_reference.update(cx, |reference, cx| {
  7754	                reference.settle(&write, result, window, cx);
  7755	            });
  7756	        }
  7757	    }
  7758	
  7759	    fn escape_key_down(
  7760	        &mut self,
  7761	        event: &KeyDownEvent,
  7762	        window: &mut Window,
  7763	        cx: &mut Context<Self>,
  7764	    ) {
  7765	        if gpui_key_identity(&event.keystroke).code == "Escape" {
  7766	            self.close_drawer_surface(window, cx);
  7767	            cx.stop_propagation();
  7768	        }
  7769	    }
  7770	
  7771	    fn begin_settings_open(&mut self, cx: &mut Context<Self>) {
  7772	        if !self.settings_state.open {
  7773	            self.settings_focus_pending = true;
  7774	            InputModality::set(cx, InputModality::Pointer);
  7775	        }
  7776	        self.settings_state.open();
  7777	    }
  7778	
  7779	    fn open_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
  7780	        if !self.settings_state.open {
  7781	            self.settings_previous_focus = window.focused(cx);
  7782	        }
  7783	        self.begin_settings_open(cx);
  7784	    }
  7785	
  7786	    fn close_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
  7787	        if self.settings_panel_focus.panel.contains_focused(window, cx) {
  7788	            if let Some(previous) = &self.settings_previous_focus {
  7789	                previous.focus(window);
  7790	            } else {
  7791	                window.blur();
  7792	            }
  7793	        }
  7794	        self.settings_previous_focus = None;
  7795	        self.settings_focus_pending = false;
  7796	        self.settings_state.close();
  7797	    }
  7798	
  7799	    /// Fold durable session events into the central Conversation engine and
  7800	    /// synchronize keyed workflow surfaces. Remote session wiring uses this
  7801	    /// seam for a contiguous event window.
  7802	    pub fn apply_session_events(
  7803	        &mut self,
  7804	        events: Vec<CentralEvent>,
  7805	        window: &mut Window,
  7806	        cx: &mut Context<Self>,
  7807	    ) {
  7808	        if let Err(error) = self.central_engine.replace_window(events) {
  7809	            eprintln!("dsh-gpui: conversation engine rejected window: {error}");
  7810	        }
  7811	        self.sync_workflow_panels(window, cx);
  7812	        cx.notify();
  7813	    }
  7814	
  7815	    /// Append one contiguous live tail event to the central engine.
  7816	    #[allow(dead_code)]
  7817	    pub fn append_session_event(
  7818	        &mut self,
  7819	        event: CentralEvent,
  7820	        window: &mut Window,
  7821	        cx: &mut Context<Self>,
  7822	    ) {
  7823	        match self.central_engine.append(event) {
  7824	            Ok(true) => {
  7825	                self.sync_workflow_panels(window, cx);
  7826	                cx.notify();
  7827	            }
  7828	            Ok(false) => {}
  7829	            Err(error) => {
  7830	                eprintln!("dsh-gpui: conversation engine rejected event: {error}");
  7831	            }
  7832	        }
  7833	    }
  7834	
  7835	    fn sync_workflow_panels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
  7836	        let nodes = self.central_engine.view_nodes("chat");
  7837	        let mut live = std::collections::HashSet::new();
  7838	        for node in &nodes {
  7839	            let Some(plan) = dsh_client_central_workflows::WorkflowChatNodePlan::from_node(node)
  7840	            else {
  7841	                continue;
  7842	            };
  7843	            live.insert(plan.node_key.clone());
  7844	            if let Some(entity) = self.workflow_panels.get(&plan.node_key) {
  7845	                let data = plan.data.clone();
  7846	                entity.update(cx, |panel, cx| {
  7847	                    panel.update_data(data, window, cx);
  7848	                });
  7849	                continue;
  7850	            }
  7851	            let parent = self.session_id.clone();
  7852	            let navigations = self.pending_navigations.clone();
  7853	            let open_session: dsh_client_ui_workflow_run::units::u156c::OpenSession =
  7854	                Rc::new(move |address: SubagentAddress| {
  7855	                    navigations.borrow_mut().push(address);
  7856	                });
  7857	            let key = plan.node_key.clone();
  7858	            let entity = cx.new(|cx| {
  7859	                WorkflowRunPanel::new(key, plan.data.clone(), parent, open_session, window, cx)
  7860	            });
  7861	            self.workflow_panels.insert(plan.node_key, entity);
  7862	        }
  7863	        self.workflow_panels.retain(|key, _| live.contains(key));
  7864	    }
  7865	
  7866	    /// Drain recorded subagent-navigation intents for the workspace/session
  7867	    /// owner once real session navigation is bound.
  7868	    #[allow(dead_code)]
  7869	    pub fn take_pending_navigations(&self) -> Vec<SubagentAddress> {
  7870	        std::mem::take(&mut *self.pending_navigations.borrow_mut())
  7871	    }
  7872	
  7873	    fn toggle_files(&mut self, _: &ToggleFiles, _: &mut Window, cx: &mut Context<Self>) {
  7874	        self.open_files_page();
  7875	        cx.notify();
  7876	    }
  7877	
  7878	    fn navigator_changed(&mut self, navigator: Entity<FilesNavigatorView>, cx: &mut Context<Self>) {
  7879	        let (selected, query, expanded, excluded_paths, include_hidden, respect_gitignore) = {
  7880	            let view = navigator.read(cx);
  7881	            (
  7882	                view.controller.state().selected.clone(),
  7883	                view.controller.state().query.clone(),
  7884	                view.controller.state().expanded.clone(),
  7885	                view.search_excluded_paths(),
  7886	                view.controller.state().show_hidden,
  7887	                view.respect_gitignore(),
  7888	            )
  7889	        };
  7890	        let search_preferences_changed = excluded_paths != self.files_search_excluded_paths
  7891	            || include_hidden != self.files_search_include_hidden
  7892	            || respect_gitignore != self.files_search_respect_gitignore;
  7893	        self.files_search_excluded_paths = excluded_paths;
  7894	        self.files_search_include_hidden = include_hidden;
  7895	        self.files_search_respect_gitignore = respect_gitignore;
  7896	        if expanded != self.loaded_dirs {
  7897	            self.loaded_dirs = expanded;
  7898	            self.refresh_workspace(cx);
  7899	        }
  7900	        if query != self.files_query || search_preferences_changed {
  7901	            self.files_query = query.clone();
  7902	            if query.trim().is_empty() {
  7903	                self.search_generation = self.search_generation.wrapping_add(1);
  7904	                self.pending_search = None;
  7905	                let entries = self.base_entries.clone();
  7906	                self.apply_file_entries(entries, false, cx);
  7907	            } else {
  7908	                self.spawn_workspace_search(query, cx);
  7909	            }
  7910	        }
  7911	        if selected != self.selected_file {
  7912	            if let Some(path) = selected {
  7913	                self.select_workspace_file(path, cx);
  7914	            }
  7915	        }
  7916	    }
  7917	
  7918	    fn apply_file_entries(
  7919	        &mut self,
  7920	        entries: Vec<WorkspaceEntry>,
  7921	        truncated: bool,
  7922	        cx: &mut Context<Self>,
  7923	    ) {
  7924	        self.workspace_truncated = truncated;
  7925	        let searching = !self.files_query.trim().is_empty();
  7926	        self.files_navigator.update(cx, move |view, cx| {
  7927	            let expand: Vec<String> = if searching {
  7928	                entries
  7929	                    .iter()
  7930	                    .filter(|entry| entry.kind == FileEntryKind::Directory)
  7931	                    .map(|entry| entry.path.clone())
  7932	                    .collect()
  7933	            } else {
  7934	                Vec::new()
  7935	            };
  7936	            view.controller.replace_entries(entries);
  7937	            view.controller.set_truncated(truncated);
  7938	            for path in expand {
  7939	                view.controller.expand(&path);
  7940	            }
  7941	            cx.notify();
  7942	        });
  7943	    }
  7944	
  7945	    fn refresh_workspace(&mut self, cx: &mut Context<Self>) {
  7946	        let Some(backend) = self.workspace.clone() else {
  7947	            return;
  7948	        };
  7949	        self.scan_generation = self.scan_generation.wrapping_add(1);
  7950	        let generation = self.scan_generation;
  7951	        if self.scan_in_flight {
  7952	            self.scan_pending = true;
  7953	            return;
  7954	        }
  7955	        self.scan_in_flight = true;
  7956	        self.scan_pending = false;
  7957	        self.files_navigator.update(cx, |view, cx| {
  7958	            view.controller.set_root_loading(true);
  7959	            cx.notify();
  7960	        });
  7961	        let expanded: Vec<String> = self.loaded_dirs.iter().cloned().collect();
  7962	        cx.spawn(async move |this, cx| {
  7963	            let scan = cx
  7964	                .background_executor()
  7965	                .spawn(async move { backend.scan_visible(&expanded) })
  7966	                .await;
  7967	            let _ = this.update(cx, |this, cx| {
  7968	                this.scan_in_flight = false;
  7969	                this.files_navigator.update(cx, |view, cx| {
  7970	                    view.controller.set_root_loading(false);
  7971	                    cx.notify();
  7972	                });
  7973	                if generation == this.scan_generation {
  7974	                    match scan {
  7975	                        Ok(scan) => {
  7976	                            this.workspace_error = None;
  7977	                            this.base_entries = scan.entries.clone();
  7978	                            if this.files_query.trim().is_empty() {
  7979	                                this.apply_file_entries(scan.entries, scan.truncated, cx);
  7980	                            } else {
  7981	                                let query = this.files_query.clone();
  7982	                                this.spawn_workspace_search(query, cx);
  7983	                            }
  7984	                        }
  7985	                        Err(error) => this.workspace_error = Some(error),
  7986	                    }
  7987	                }
  7988	                let pending = this.scan_pending;
  7989	                this.scan_pending = false;
  7990	                if pending {
  7991	                    this.refresh_workspace(cx);
  7992	                }
  7993	                cx.notify();
  7994	            });
  7995	        })
  7996	        .detach();
  7997	    }
  7998	
  7999	    fn poll_selected_document(&mut self, cx: &mut Context<Self>) {
  8000	        if self.document_poll_in_flight {
  8001	            return;
  8002	        }
  8003	        let (Some(path), Some(backend)) = (self.selected_file.clone(), self.workspace.clone())
  8004	        else {
  8005	            return;
  8006	        };
  8007	        self.document_poll_in_flight = true;
  8008	        let known = self.preview_tab.version.clone();
  8009	        let workspace_generation = self.file_workspace_generation;
  8010	        let poll_path = path.clone();
  8011	        let generation = self.document_generation;
  8012	        let selected_path = path.clone();
  8013	        cx.spawn(async move |this, cx| {
  8014	            let version = cx
  8015	                .background_executor()
  8016	                .spawn(async move { backend.version(&poll_path) })
  8017	                .await;
  8018	            let _ = this.update(cx, |this, cx| {
  8019	                this.document_poll_in_flight = false;
  8020	                if workspace_generation != this.file_workspace_generation
  8021	                    || this.selected_file.as_deref() != Some(path.as_str())
  8022	                {
  8023	                    return;
  8024	                }
  8025	                if generation != this.document_generation
  8026	                    || this.selected_file.as_deref() != Some(selected_path.as_str())
  8027	                    || !this.preview_tab.auto_refresh
  8028	                {
  8029	                    return;
  8030	                }
  8031	                match version {
  8032	                    Ok(Some(version)) if Some(&version) != known.as_ref() => {
  8033	                        this.load_selected_document(cx);
  8034	                    }
  8035	                    Ok(None) if this.preview_tab.failure.is_none() => {
  8036	                        this.preview_tab.failure = Some(RemoteFailure::new(
  8037	                            "workspace-file/absent",
  8038	                            "file is absent",
  8039	                        ));
  8040	                        this.preview_tab.loading = false;
  8041	                        this.update_document_snapshot(cx);
  8042	                    }
  8043	                    _ => {}
  8044	                }
  8045	            });
  8046	        })
  8047	        .detach();
  8048	    }
  8049	
  8050	    /// Poll the real filesystem backend at desktop UI cadence. This preserves
  8051	    /// live-refresh behavior on platforms where the local capability does not
  8052	    /// expose an invalidation stream through the migrated units yet.
  8053	    fn start_workspace_polling(&mut self, cx: &mut Context<Self>) {
  8054	        cx.spawn(async move |this, cx| {
  8055	            loop {
  8056	                cx.background_executor().timer(Duration::from_secs(2)).await;
  8057	                let alive = this
  8058	                    .update(cx, |this, cx| {
  8059	                        if this.files_open {
  8060	                            this.refresh_workspace(cx);
  8061	                        }
  8062	                        if this.preview_tab.auto_refresh {
  8063	                            this.poll_selected_document(cx);
  8064	                        }
  8065	                    })
  8066	                    .is_ok();
  8067	                if !alive {
  8068	                    break;
  8069	                }
  8070	            }
  8071	        })
  8072	        .detach();
  8073	    }
  8074	
  8075	    fn spawn_workspace_search(&mut self, query: String, cx: &mut Context<Self>) {
  8076	        let Some(backend) = self.workspace.clone() else {
  8077	            return;
  8078	        };
  8079	        self.search_generation = self.search_generation.wrapping_add(1);
  8080	        let generation = self.search_generation;
  8081	        if self.search_in_flight {
  8082	            self.pending_search = Some(query);
  8083	            return;
  8084	        }
  8085	        self.search_in_flight = true;
  8086	        let excluded_paths = self.files_search_excluded_paths.clone();
  8087	        let include_hidden = self.files_search_include_hidden;
  8088	        let respect_gitignore = self.files_search_respect_gitignore;
  8089	        cx.spawn(async move |this, cx| {
  8090	            cx.background_executor()
  8091	                .timer(Duration::from_millis(150))
  8092	                .await;
  8093	            let search_backend = backend.clone();
  8094	            let search_query = query.clone();
  8095	            let scan = cx
  8096	                .background_executor()
  8097	                .spawn(async move {
  8098	                    search_backend.search_entries_with_options(
  8099	                        &search_query,
  8100	                        &excluded_paths,
  8101	                        include_hidden,
  8102	                        respect_gitignore,
  8103	                    )
  8104	                })
  8105	                .await;
  8106	            let _ = this.update(cx, |this, cx| {
  8107	                this.search_in_flight = false;
  8108	                if generation == this.search_generation && this.files_query == query {
  8109	                    match scan {
  8110	                        Ok(scan) => {
  8111	                            this.workspace_error = None;
  8112	                            this.apply_file_entries(scan.entries, scan.truncated, cx);
  8113	                        }
  8114	                        Err(error) => this.workspace_error = Some(error),
  8115	                    }
  8116	                }
  8117	                let pending = this.pending_search.take();
  8118	                if let Some(pending) = pending {
  8119	                    this.spawn_workspace_search(pending, cx);
  8120	                }
  8121	                cx.notify();
  8122	            });
  8123	        })
  8124	        .detach();
  8125	    }
  8126	
  8127	    fn load_document_data(
  8128	        backend: &WorkspaceBackend,
  8129	        path: &str,
  8130	        implementation: &DocumentPreviewDefinition,
  8131	    ) -> Result<TextTabState, RemoteFailure> {
  8132	        let mut tab = TextTabState {
  8133	            mode: Some(implementation.loading),
  8134	            content_renderer_id: Some(implementation.id.clone()),
  8135	            loading: true,
  8136	            ..TextTabState::default()
  8137	        };
  8138	        let result =
  8139	            match implementation.loading {
  8140	                DocumentLoadMode::TextPages => {
  8141	                    backend
  8142	                        .read_text_page(path)
  8143	                        .map(|(text, lines, eof, version)| {
  8144	                            tab.version = Some(version);
  8145	                            tab.eof = eof;
  8146	                            tab.pages.insert(
  8147	                                1,
  8148	                                TextPage {
  8149	                                    text,
  8150	                                    lines: lines as u32,
  8151	                                },
  8152	                            );
  8153	                        })
  8154	                }
  8155	                DocumentLoadMode::BytesComplete => backend
  8156	                    .read_bytes(path, BINARY_PREVIEW_BYTES)
  8157	                    .map(|(data, version)| {
  8158	                        let absolute_path = backend
  8159	                            .absolute_child(path)
  8160	                            .map(|path| path.display().to_string())
  8161	                            .unwrap_or_else(|_| path.to_string());
  8162	                        tab.version = Some(version.clone());
  8163	                        tab.complete = Some(DocumentFileBytes {
  8164	                            absolute_path,
  8165	                            version,
  8166	                            data,
  8167	                        });
  8168	                        tab.eof = true;
  8169	                    }),
  8170	                DocumentLoadMode::Renderer => Ok(()),
  8171	            };
  8172	        tab.loading = false;
  8173	        if let Err(message) = result {
  8174	            tab.failure = Some(RemoteFailure::new("workspace-file/read-failed", message));
  8175	        }
  8176	        Ok(tab)
  8177	    }
  8178	
  8179	    fn implementation_for(&self, path: &str) -> DocumentPreviewDefinition {
  8180	        let candidates = matching_document_previews(&self.preview_definitions, path);
  8181	        if let Some(active) = self.active_preview_id.as_deref() {
  8182	            if let Some(found) = candidates.iter().find(|candidate| candidate.id == active) {
  8183	                return found.clone();
  8184	            }
  8185	        }
  8186	        if let Some(first) = candidates.first() {
  8187	            return first.clone();
  8188	        }
  8189	        self.preview_definitions
  8190	            .iter()
  8191	            .find(|definition| definition.id.ends_with("/text"))
  8192	            .or_else(|| self.preview_definitions.last())
  8193	            .expect("builtin document previews include text")
  8194	            .clone()
  8195	    }
  8196	
  8197	    fn update_document_snapshot(&mut self, cx: &mut Context<Self>) {
  8198	        let snapshot = if let Some(path) = self.selected_file.clone() {
  8199	            let mut implementations = matching_document_previews(&self.preview_definitions, &path);
  8200	            if implementations.is_empty() {
  8201	                implementations.push(self.implementation_for(&path));
  8202	            }
  8203	            let active = self
  8204	                .active_preview_id
  8205	                .as_deref()
  8206	                .and_then(|active| {
  8207	                    implementations
  8208	                        .iter()
  8209	                        .find(|implementation| implementation.id == active)
  8210	                        .cloned()
  8211	                })
  8212	                .or_else(|| implementations.first().cloned());
  8213	            let content = document_content(&self.preview_tab);
  8214	            let data = active.as_ref().map_or_else(
  8215	                || DocumentData::None,
  8216	                |implementation| {
  8217	                    derive_document_data(
  8218	                        implementation,
  8219	                        &path,
  8220	                        content.as_ref(),
  8221	                        ExcelLimits::default(),
  8222	                        None,
  8223	                    )
  8224	                },
  8225	            );
  8226	            DocumentPreviewSnapshot {
  8227	                tab_id: format!("file:{path}"),
  8228	                title: path.rsplit('/').next().unwrap_or(path.as_str()).into(),
  8229	                path: path.clone(),
  8230	                implementations,
  8231	                active_implementation: active,
  8232	                tab: Some(self.preview_tab.clone()),
  8233	                zoom: self.preview_zoom,
  8234	                data,
  8235	                active_failure: self.preview_tab.failure.clone(),
  8236	                selected_sheet: 0,
  8237	            }
  8238	        } else {
  8239	            DocumentPreviewSnapshot::default()
  8240	        };
  8241	        self.document_preview.update(cx, |view, cx| {
  8242	            view.update_snapshot(snapshot, cx);
  8243	        });
  8244	    }
  8245	
  8246	    fn load_selected_document(&mut self, cx: &mut Context<Self>) {
  8247	        let Some(path) = self.selected_file.clone() else {
  8248	            self.update_document_snapshot(cx);
  8249	            return;
  8250	        };
  8251	        let Some(backend) = self.workspace.clone() else {
  8252	            return;
  8253	        };
  8254	        let implementation = self.implementation_for(&path);
  8255	        self.active_preview_id = Some(implementation.id.clone());
  8256	        self.preview_tab = TextTabState {
  8257	            mode: Some(implementation.loading),
  8258	            content_renderer_id: Some(implementation.id.clone()),
  8259	            loading: true,
  8260	            ..TextTabState::default()
  8261	        };
  8262	        self.update_document_snapshot(cx);
  8263	        self.document_generation = self.document_generation.wrapping_add(1);
  8264	        let generation = self.document_generation;
  8265	        if self.document_in_flight {
  8266	            self.pending_document_load = true;
  8267	            return;
  8268	        }
  8269	        self.document_in_flight = true;
  8270	        cx.spawn(async move |this, cx| {
  8271	            let load_path = path.clone();
  8272	            let load_implementation = implementation.clone();
  8273	            let result = cx
  8274	                .background_executor()
  8275	                .spawn(async move {
  8276	                    Self::load_document_data(&backend, &load_path, &load_implementation)
  8277	                })
  8278	                .await;
  8279	            let _ = this.update(cx, |this, cx| {
  8280	                this.document_in_flight = false;
  8281	                if generation == this.document_generation {
  8282	                    match result {
  8283	                        Ok(tab) => this.preview_tab = tab,
  8284	                        Err(failure) => {
  8285	                            this.preview_tab.loading = false;
  8286	                            this.preview_tab.failure = Some(failure);
  8287	                        }
  8288	                    }
  8289	                    this.update_document_snapshot(cx);
  8290	                }
  8291	                let pending = this.pending_document_load;
  8292	                this.pending_document_load = false;
  8293	                if pending {
  8294	                    this.load_selected_document(cx);
  8295	                }
  8296	                cx.notify();
  8297	            });
  8298	        })
  8299	        .detach();
  8300	    }
  8301	
  8302	    fn select_workspace_file(&mut self, path: String, cx: &mut Context<Self>) {
  8303	        if self.selected_file.as_deref() == Some(path.as_str()) {
  8304	            return;
  8305	        }
  8306	        self.selected_file = Some(path.clone());
  8307	        self.preview_zoom = ZoomPreference::default();
  8308	        if let Some(workspace) = &self.workspace {
  8309	            if let Ok(absolute) = workspace.absolute_child(&path) {
  8310	                *self.open_path_cell.borrow_mut() = Some(absolute.display().to_string());
  8311	            }
  8312	        }
  8313	        let selection = path.clone();
  8314	        self.files_navigator.update(cx, |view, _cx| {
  8315	            view.controller.select(&selection);
  8316	        });
  8317	        self.update_open_target(cx);
  8318	        self.load_selected_document(cx);
  8319	        cx.notify();
  8320	    }
  8321	
  8322	    fn open_applications(&self, locale: Locale) -> Vec<OpenTargetApplication> {
  8323	        self.open_apps
  8324	            .iter()
  8325	            .filter_map(|id| {
  8326	                let key = app_label_key(id)?;
  8327	                Some(OpenTargetApplication {
  8328	                    id: id.clone(),
  8329	                    name: open_in_app_message(locale, key),
  8330	                    icon: None,
  8331	                })
  8332	            })
  8333	            .collect()
  8334	    }
  8335	
  8336	    fn update_open_target(&mut self, cx: &mut Context<Self>) {
  8337	        let locale = cx
  8338	            .try_global::<Catalog>()
  8339	            .map_or(Locale::En, |catalog| catalog.locale());
  8340	        let applications = self.open_applications(locale);
  8341	        let default_id = applications.first().map(|app| app.id.clone());
  8342	        let spec = OpenTargetSpec {
  8343	            kind: if self.selected_file.is_some() {
  8344	                OpenTargetKind::File
  8345	            } else {
  8346	                OpenTargetKind::Directory
  8347	            },
  8348	            applications,
  8349	            default_id,
  8350	            failed: false,
  8351	            busy: false,
  8352	            loading: false,
  8353	            prominent: false,
  8354	            shortcut_keys: None,
  8355	            execute: self.open_execute.clone(),
  8356	            report: self.open_report.clone(),
  8357	            refresh: None,
  8358	        };
  8359	        self.open_target.update(cx, |view, cx| {
  8360	            view.update_spec(spec, cx);
  8361	        });
  8362	    }
  8363	
  8364	    fn load_open_apps(&mut self, cx: &mut Context<Self>) {
  8365	        let handle = self.runtime_handle.clone();
  8366	        cx.spawn(async move |this, cx| {
  8367	            let (tx, rx) = tokio::sync::oneshot::channel();
  8368	            handle.spawn(async move {
  8369	                let _ = tx.send(available_open_apps().await);
  8370	            });
  8371	            let apps = rx.await.unwrap_or_default();
  8372	            let _ = this.update(cx, |this, cx| {
  8373	                this.open_apps = apps;
  8374	                if this.open_path_cell.borrow().is_none() {
  8375	                    if let Some(workspace) = &this.workspace {
  8376	                        *this.open_path_cell.borrow_mut() =
  8377	                            Some(workspace.root().display().to_string());
  8378	                    }
  8379	                }
  8380	                this.update_open_target(cx);
  8381	                cx.notify();
  8382	            });
  8383	        })
  8384	        .detach();
  8385	    }
  8386	
  8387	    fn spawn_open_workspace_path(
  8388	        &mut self,
  8389	        workspace_path: &str,
  8390	        operation: OpenTargetOperation,
  8391	        cx: &mut Context<Self>,
  8392	    ) {
  8393	        let Some(backend) = self.workspace.clone() else {
  8394	            return;
  8395	        };
  8396	        let path = match backend.absolute_child(workspace_path) {
  8397	            Ok(path) => path.display().to_string(),
  8398	            Err(error) => {
  8399	                self.workspace_error = Some(error);
  8400	                cx.notify();
  8401	                return;
  8402	            }
  8403	        };
  8404	        let handle = self.runtime_handle.clone();
  8405	        let source = self.open_toast_source.clone();
  8406	        cx.spawn(async move |this, cx| {
  8407	            let (tx, rx) = tokio::sync::oneshot::channel();
  8408	            handle.spawn(async move {
  8409	                let outcome = open_target_path(&path, operation).await;
  8410	                let _ = tx.send(outcome);
  8411	            });
  8412	            let outcome = rx
  8413	                .await
  8414	                .unwrap_or(OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError));
  8415	            source.report(outcome);
  8416	            let _ = this.update(cx, |_, cx| cx.notify());
  8417	        })
  8418	        .detach();
  8419	    }
  8420	
  8421	    fn spawn_open_selected(&mut self, operation: OpenTargetOperation, cx: &mut Context<Self>) {
  8422	        let Some(path) = self.open_path_cell.borrow().clone() else {
  8423	            return;
  8424	        };
  8425	        let handle = self.runtime_handle.clone();
  8426	        let source = self.open_toast_source.clone();
  8427	        cx.spawn(async move |this, cx| {
  8428	            let (tx, rx) = tokio::sync::oneshot::channel();
  8429	            handle.spawn(async move {
  8430	                let outcome = open_target_path(&path, operation).await;
  8431	                let _ = tx.send(outcome);
  8432	            });
  8433	            let outcome = rx
  8434	                .await
  8435	                .unwrap_or(OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError));
  8436	            source.report(outcome);
  8437	            let _ = this.update(cx, |_, cx| cx.notify());
  8438	        })
  8439	        .detach();
  8440	    }
  8441	
  8442	    fn document_event(&mut self, event: &DocumentPreviewEvent, cx: &mut Context<Self>) {
  8443	        match event {
  8444	            DocumentPreviewEvent::Reload => self.load_selected_document(cx),
  8445	            DocumentPreviewEvent::ToggleWrap => {
  8446	                self.preview_tab.wrap = !self.preview_tab.wrap;
  8447	                self.update_document_snapshot(cx);
  8448	            }
  8449	            DocumentPreviewEvent::ToggleAutoRefresh => {
  8450	                self.preview_tab.auto_refresh = !self.preview_tab.auto_refresh;
  8451	                self.update_document_snapshot(cx);
  8452	            }
  8453	            DocumentPreviewEvent::FitWidth => {
  8454	                self.preview_zoom = ZoomPreference::FitWidth;
  8455	                self.update_document_snapshot(cx);
  8456	            }
  8457	            DocumentPreviewEvent::ZoomFixed(scale) => {
  8458	                self.preview_zoom = ZoomPreference::Fixed { scale: *scale };
  8459	                self.update_document_snapshot(cx);
  8460	            }
  8461	            DocumentPreviewEvent::SelectRenderer(id) => {
  8462	                self.active_preview_id = Some(id.clone());
  8463	                self.load_selected_document(cx);
  8464	            }
  8465	            DocumentPreviewEvent::OpenExternally => {
  8466	                self.spawn_open_selected(OpenTargetOperation::Default, cx);
  8467	            }
  8468	            DocumentPreviewEvent::Copy => {
  8469	                let text = match document_content(&self.preview_tab) {
  8470	                    Some(dsh_client_ui_sidebar_documentpreview::units::u164a::face::DocumentContent::Text { text, .. }) => text,
  8471	                    _ => self.selected_file.clone().unwrap_or_default(),
  8472	                };
  8473	                cx.write_to_clipboard(ClipboardItem::new_string(text));
  8474	            }
  8475	            DocumentPreviewEvent::ZoomIn | DocumentPreviewEvent::ZoomOut => {}
  8476	            DocumentPreviewEvent::SelectSheet(index) => {
  8477	                self.document_preview.update(cx, |view, cx| {
  8478	                    let mut snapshot = view.snapshot().clone();
  8479	                    snapshot.selected_sheet = *index;
  8480	                    view.update_snapshot(snapshot, cx);
  8481	                });
  8482	            }
  8483	        }
  8484	        cx.notify();
  8485	    }
  8486	
  8487	    fn begin_file_operation_at(
  8488	        &mut self,
  8489	        kind: FileOperationKind,
  8490	        target: String,
  8491	        window: &mut Window,
  8492	        cx: &mut Context<Self>,
  8493	    ) {
  8494	        let draft = match kind {
  8495	            FileOperationKind::NewFile | FileOperationKind::NewFolder => String::new(),
  8496	            FileOperationKind::Rename | FileOperationKind::Delete => target
  8497	                .rsplit('/')
  8498	                .next()
  8499	                .unwrap_or(target.as_str())
  8500	                .to_string(),
  8501	        };
  8502	        self.file_context_menu = None;
  8503	        self.operation = Some(FileOperationState {
  8504	            kind,
  8505	            target,
  8506	            draft,
  8507	        });
  8508	        window.focus(&self.operation_focus);
  8509	        cx.notify();
  8510	    }
  8511	
  8512	    fn begin_file_operation(
  8513	        &mut self,
  8514	        kind: FileOperationKind,
  8515	        window: &mut Window,
  8516	        cx: &mut Context<Self>,
  8517	    ) {
  8518	        let selected = self.selected_file.clone();
  8519	        let target = match kind {
  8520	            FileOperationKind::NewFile | FileOperationKind::NewFolder => selected
  8521	                .as_deref()
  8522	                .and_then(|path| path.rsplit_once('/').map(|(parent, _)| parent.to_string()))
  8523	                .unwrap_or_default(),
  8524	            FileOperationKind::Rename | FileOperationKind::Delete => {
  8525	                let Some(path) = selected else {
  8526	                    self.workspace_status = Some("Select a file first".into());
  8527	                    cx.notify();
  8528	                    return;
  8529	                };
  8530	                path
  8531	            }
  8532	        };
  8533	        self.begin_file_operation_at(kind, target, window, cx);
  8534	    }
  8535	
  8536	    fn commit_file_operation(&mut self, cx: &mut Context<Self>) {
  8537	        let Some(operation) = self.operation.take() else {
  8538	            return;
  8539	        };
  8540	        let Some(backend) = self.workspace.clone() else {
  8541	            return;
  8542	        };
  8543	        let draft = operation.draft.trim().to_string();
  8544	        let path = match operation.kind {
  8545	            FileOperationKind::NewFile | FileOperationKind::NewFolder => {
  8546	                if draft.is_empty() {
  8547	                    self.workspace_error = Some("Enter a file name".into());
  8548	                    cx.notify();
  8549	                    return;
  8550	                }
  8551	                if operation.target.is_empty() {
  8552	                    draft.clone()
  8553	                } else {
  8554	                    format!("{}/{draft}", operation.target)
  8555	                }
  8556	            }
  8557	            FileOperationKind::Rename | FileOperationKind::Delete => operation.target.clone(),
  8558	        };
  8559	        match backend.perform_operation(operation.kind, &path, &draft) {
  8560	            Ok(message) => {
  8561	                self.workspace_status = Some(message);
  8562	                self.workspace_error = None;
  8563	                if operation.kind == FileOperationKind::Delete
  8564	                    && self.selected_file.as_deref() == Some(path.as_str())
  8565	                {
  8566	                    self.selected_file = None;
  8567	                    *self.open_path_cell.borrow_mut() = self
  8568	                        .workspace
  8569	                        .as_ref()
  8570	                        .map(|workspace| workspace.root().display().to_string());
  8571	                    self.update_document_snapshot(cx);
  8572	                }
  8573	                self.refresh_workspace(cx);
  8574	            }
  8575	            Err(error) => {
  8576	                self.workspace_error = Some(error);
  8577	            }
  8578	        }
  8579	        cx.notify();
  8580	    }
  8581	
  8582	    fn file_operation_key(
  8583	        &mut self,
  8584	        event: &KeyDownEvent,
  8585	        _window: &mut Window,
  8586	        cx: &mut Context<Self>,
  8587	    ) {
  8588	        if self.operation.is_none() {
  8589	            return;
  8590	        }
  8591	        let key = event.keystroke.key.as_str();
  8592	        match key {
  8593	            "escape" => self.operation = None,
  8594	            "enter" => return self.commit_file_operation(cx),
  8595	            "backspace" => {
  8596	                if let Some(operation) = &mut self.operation {
  8597	                    operation.draft.pop();
  8598	                }
  8599	            }
  8600	            "tab" => return,
  8601	            _ => {
  8602	                if let Some(operation) = &mut self.operation {
  8603	                    if let Some(ch) = &event.keystroke.key_char {
  8604	                        operation.draft.push_str(ch);
  8605	                    }
  8606	                }
  8607	            }
  8608	        }
  8609	        cx.stop_propagation();
  8610	        cx.notify();
  8611	    }
  8612	
  8613	    fn import_external_paths(&mut self, paths: &[std::path::PathBuf], cx: &mut Context<Self>) {
  8614	        let Some(backend) = self.workspace.clone() else {
  8615	            return;
  8616	        };
  8617	        let destination = self
  8618	            .selected_file
  8619	            .as_deref()
  8620	            .and_then(|path| path.rsplit_once('/').map(|(parent, _)| parent.to_string()))
  8621	            .unwrap_or_default();
  8622	        let paths = paths.to_vec();
  8623	        let generation = self.file_workspace_generation;
  8624	        self.workspace_status = Some("Importing dropped files…".into());
  8625	        cx.notify();
  8626	        cx.spawn(async move |this, cx| {
  8627	            let imported = cx
  8628	                .background_executor()
  8629	                .spawn(async move { backend.import_paths(&paths, &destination) })
  8630	                .await;
  8631	            let _ = this.update(cx, |this, cx| {
  8632	                if generation != this.file_workspace_generation {
  8633	                    return;
  8634	                }
  8635	                match imported {
  8636	                    Ok(paths) => {
  8637	                        this.workspace_status = Some(format!("Imported {} item(s)", paths.len()));
  8638	                        this.workspace_error = None;
  8639	                        let mentions: Vec<String> = paths
  8640	                            .iter()
  8641	                            .filter_map(|path| format_mention(path, ReferenceKind::File, true))
  8642	                            .collect();
  8643	                        if !mentions.is_empty() {
  8644	                            this.composer.update(cx, |bar, cx| {
  8645	                                bar.editor().update(cx, |input, cx| {
  8646	                                    let mut draft = input.draft().text().to_owned();
  8647	                                    for mention in mentions {
  8648	                                        if !draft.is_empty() && !draft.ends_with([' ', '\n']) {
  8649	                                            draft.push(' ');
  8650	                                        }
  8651	                                        draft.push_str(&mention);
  8652	                                    }
  8653	                                    input.set_draft(Draft::new(draft.as_str()), cx);
  8654	                                });
  8655	                            });
  8656	                        }
  8657	                        this.refresh_workspace(cx);
  8658	                    }
  8659	                    Err(error) => this.workspace_error = Some(error),
  8660	                }
  8661	                cx.notify();
  8662	            });
  8663	        })
  8664	        .detach();
  8665	    }
  8666	
  8667	    fn open_reference(&mut self, path: &str, cx: &mut Context<Self>) {
  8668	        let Some(workspace) = self.workspace.clone() else {
  8669	            return;
  8670	        };
  8671	        let Some(relative) = workspace.workspace_relative(path) else {
  8672	            self.workspace_error = Some(format!("{path} is outside the workspace"));
  8673	            cx.notify();
  8674	            return;
  8675	        };
  8676	        self.open_files_page();
  8677	        self.select_workspace_file(relative, cx);
  8678	    }
  8679	
  8680	    fn file_mentions(text: &str) -> Vec<(String, String)> {
  8681	        let mut out = Vec::new();
  8682	        let mut at = 0;
  8683	        while let Some(mention) = next_mention(text, at, ReferenceKind::File) {
  8684	            out.push((mention.path.to_string(), mention.label.to_string()));
  8685	            at = mention.span.end;
  8686	        }
  8687	        out
  8688	    }
  8689	
  8690	    fn toggle_sidebar(&mut self, _: &ToggleSidebar, _: &mut Window, cx: &mut Context<Self>) {
  8691	        self.sidebar_open = !self.sidebar_open;
  8692	        self.sidebar_state.collapsed = !self.sidebar_open;
  8693	        cx.notify();
  8694	    }
  8695	
  8696	    fn close_drawer(&mut self, _: &CloseDrawer, window: &mut Window, cx: &mut Context<Self>) {
  8697	        self.close_drawer_surface(window, cx);
  8698	    }
  8699	
  8700	    fn close_drawer_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) {
  8701	        if self.terminal_shell_menu_open {
  8702	            self.close_terminal_shell_menu();
  8703	            cx.notify();
  8704	            return;
  8705	        }
  8706	        if self.settings_state.open {
  8707	            self.settings_state.close();
  8708	            cx.notify();
  8709	            return;
  8710	        }
  8711	        if self.sidebar_state.more_open {
  8712	            self.sidebar_state.more_open = false;
  8713	            window.focus(&self.sidebar_more_focus.anchor);
  8714	            cx.notify();
  8715	            return;
  8716	        }
  8717	        if SidebarPresentation::for_viewport(f32::from(window.viewport_size().width))
  8718	            == SidebarPresentation::Drawer
  8719	        {
  8720	            self.sidebar_open = false;
  8721	            self.sidebar_state.collapsed = true;
  8722	            cx.notify();
  8723	        }
  8724	    }
  8725	
  8726	    fn start_workspace_session(&mut self, workspace_id: String, cx: &mut Context<Self>) {
  8727	        let (sessions, workspaces, terminals) = {
  8728	            let runtime = self.runtime.read(cx);
  8729	            (
  8730	                runtime.sessions.clone(),
  8731	                runtime.workspaces.clone(),
  8732	                runtime.terminals.clone(),
  8733	            )
  8734	        };
  8735	        let (Some(sessions), Some(workspaces), Some(terminals)) = (sessions, workspaces, terminals)
  8736	        else {
  8737	            return;
  8738	        };
  8739	        self.workspace_view_store
  8740	            .set_group_expanded(workspace_id.clone(), true);
  8741	        let runtime_entity = self.runtime.clone();
  8742	        cx.spawn(async move |_, cx| {
  8743	            let result =
  8744	                connect_workspace_session(sessions.clone(), workspaces, workspace_id, None).await;
  8745	            match result {
  8746	                Ok(hint) => {
  8747	                    let session_id = hint.session_id.clone();
  8748	                    let _ = cx.update(|cx| {
  8749	                        install_session_runtime(
  8750	                            runtime_entity,
  8751	                            sessions,
  8752	                            terminals,
  8753	                            session_id,
  8754	                            Some(hint),
  8755	                            cx,
  8756	                        )
  8757	                    });
  8758	                }
  8759	                Err(error) => {
  8760	                    let _ = runtime_entity.update(cx, |runtime, cx| {
  8761	                        runtime.error = Some(error);
  8762	                        cx.notify();
  8763	                    });
  8764	                }
  8765	            }
  8766	        })
  8767	        .detach();
  8768	    }
  8769	
  8770	    fn reset_session(&mut self, cx: &mut Context<Self>) {
  8771	        self.sidebar_state.active_panel_id = None;
  8772	        self.start_session_with_options(None, None, cx);
  8773	    }
  8774	
  8775	    fn start_creator_draft(&mut self, cx: &mut Context<Self>) {
  8776	        let prompt = entry_customization::creator_prompt(
  8777	            EntryRegion::Sidebar,
  8778	            cx.global::<Catalog>().locale(),
  8779	        );
  8780	        self.start_session_with_options(Some("cordis".to_owned()), Some(prompt.to_owned()), cx);
  8781	    }
  8782	
  8783	    fn start_rightbar_creator_draft(&mut self, cx: &mut Context<Self>) {
  8784	        let prompt = entry_customization::creator_prompt(
  8785	            EntryRegion::Rightbar,
  8786	            cx.global::<Catalog>().locale(),
  8787	        );
  8788	        self.start_session_with_options(Some("cordis".to_owned()), Some(prompt.to_owned()), cx);
  8789	    }
  8790	
  8791	    /// Shared workspace-session starter. `draft_prompt` models
  8792	    /// `startSession(undefined, { prompt, whenDraftExists: 'append' })`: the
  8793	    /// current text is retained and the localized Creator instructions are
  8794	    /// appended as new paragraphs after the target blank session is installed.
  8795	    fn start_session_with_options(
  8796	        &mut self,
  8797	        agent_preset: Option<String>,
  8798	        draft_prompt: Option<String>,
  8799	        cx: &mut Context<Self>,
  8800	    ) {
  8801	        self.sidebar_state.active_panel_id = None;
  8802	        self.usage_open_turns.clear();
  8803	        self.copied_turn = None;
  8804	        let previous_draft = if draft_prompt.is_some() {
  8805	            Some(self.composer_draft_text(cx))
  8806	        } else {
  8807	            None
  8808	        };
  8809	        self.composer_stats_open = ComposerStatsOpen::default();
  8810	        self.reset_session_with_preset(agent_preset, true, draft_prompt, previous_draft, cx);
  8811	    }
  8812	
  8813	    /// Enter the self-referential authoring flow. When navigation will reuse
  8814	    /// the visible blank, stage `cordis` so the chip announces it; when that
  8815	    /// blank already carries another preset, session creation owns the new
  8816	    /// composition and the stage stays untouched, as in the oracle.
  8817	    fn start_creator_session(&mut self, cx: &mut Context<Self>) {
  8818	        let main_blank = self
  8819	            .sync_agent_preset_current_session(cx)
  8820	            .filter(|session| session.blank);
  8821	        let stage_for_reused_blank = main_blank.as_ref().is_none_or(|session| {
  8822	            session
  8823	                .agent_preset
  8824	                .as_deref()
  8825	                .is_none_or(|preset| preset == "cordis")
  8826	        });
  8827	        if stage_for_reused_blank {
  8828	            self.agent_preset_seat_controller.stage("cordis", true);
  8829	        }
  8830	        self.reset_session_with_preset(Some("cordis".to_owned()), false, None, None, cx);
  8831	    }
  8832	
  8833	    fn reset_session_with_preset(
  8834	        &mut self,
  8835	        agent_preset: Option<String>,
  8836	        clear_previous_draft: bool,
  8837	        draft_prompt: Option<String>,
  8838	        previous_draft: Option<String>,
  8839	        cx: &mut Context<Self>,
  8840	    ) {
  8841	        if clear_previous_draft {
  8842	            self.composer_placeholder_mode = ComposerPlaceholderMode::Hero;
  8843	            self.composer.update(cx, |bar, cx| {
  8844	                bar.editor().update(cx, |input, cx| {
  8845	                    input.set_draft(Draft::new(""), cx);
  8846	                });
  8847	            });
  8848	        }
  8849	        let (sessions, workspaces, active_session, terminals) = {
  8850	            let runtime = self.runtime.read(cx);
  8851	            (
  8852	                runtime.sessions.clone(),
  8853	                runtime.workspaces.clone(),
  8854	                runtime.active_session_id.clone(),
  8855	                runtime.terminals.clone(),
  8856	            )
  8857	        };
  8858	        let (Some(sessions), Some(workspaces), Some(terminals)) = (sessions, workspaces, terminals)
  8859	        else {
  8860	            return;
  8861	        };
  8862	        let runtime_entity = self.runtime.clone();
  8863	        let composer_entity = self.composer.clone();
  8864	        cx.spawn(async move |_, cx| {
  8865	            let target = {
  8866	                let workspace_snapshot = workspaces.snapshot();
  8867	                let session_list = sessions.list_snapshot();
  8868	                active_session
  8869	                    .as_ref()
  8870	                    .and_then(|session| {
  8871	                        workspace_location_for_session(&workspace_snapshot, &session_list, session)
  8872	                    })
  8873	                    .map(|(workspace_id, _)| workspace_id)
  8874	                    .or_else(|| recent_workspace_id(&workspace_snapshot.items, &session_list))
  8875	            };
  8876	            let mut target = target;
  8877	            if target.is_none() {
  8878	                let workspace_snapshot = workspaces.snapshot();
  8879	                let session_list = sessions.list_snapshot();
  8880	                if workspace_snapshot.items.is_empty() && session_list.ids.is_empty() {
  8881	                    if let workspace_api::RemoteResult::Ok(Some(value)) =
  8882	                        workspaces.initialize_default(None).await
  8883	                    {
  8884	                        target = Some(value.workspace.workspace_id);
  8885	                    }
  8886	                }
  8887	            }
  8888	            let Some(target) = target else {
  8889	                let _ = runtime_entity.update(cx, |runtime, cx| {
  8890	                    runtime.error = Some("no workspace is available for a new session".into());
  8891	                    cx.notify();
  8892	                });
  8893	                return;
  8894	            };
  8895	            let result =
  8896	                connect_workspace_session(sessions.clone(), workspaces, target, agent_preset).await;
  8897	            match result {
  8898	                Ok(hint) => {
  8899	                    let session_id = hint.session_id.clone();
  8900	                    let _ = cx.update(|cx| {
  8901	                        install_session_runtime(
  8902	                            runtime_entity,
  8903	                            sessions,
  8904	                            terminals,
  8905	                            session_id,
  8906	                            Some(hint),
  8907	                            cx,
  8908	                        )
  8909	                    });
  8910	                    if let Some(prompt) = draft_prompt {
  8911	                        let mut draft = previous_draft.unwrap_or_default();
  8912	                        if !draft.is_empty() {
  8913	                            draft.push('\n');
  8914	                        }
  8915	                        draft.push_str(&prompt);
  8916	                        let _ = composer_entity.update(cx, |bar, cx| {
  8917	                            bar.editor().update(cx, |input, cx| {
  8918	                                input.set_draft(Draft::new(&draft), cx);
  8919	                            });
  8920	                        });
  8921	                    }
  8922	                }
  8923	                Err(error) => {
  8924	                    let _ = runtime_entity.update(cx, |runtime, cx| {
  8925	                        runtime.error = Some(error);
  8926	                        cx.notify();
  8927	                    });
  8928	                }
  8929	            }
  8930	        })
  8931	        .detach();
  8932	    }
  8933	
  8934	    fn close_workspace_picker(&mut self, cx: &mut Context<Self>) {
  8935	        self.workspace_picker_open = false;
  8936	        self.workspace_picker = None;
  8937	        self.workspace_picker_subscription = None;
  8938	        cx.notify();
  8939	    }
  8940	
  8941	    fn workspace_choice_projection(&self, cx: &App) -> (Vec<WorkspaceChoice>, Option<String>) {
  8942	        let runtime = self.runtime.read(cx);
  8943	        let workspaces = runtime.workspaces.as_ref().map(|model| model.snapshot());
  8944	        let sessions = runtime.sessions.as_ref().map(|model| model.list_snapshot());
  8945	        let active = runtime.active_session_id.clone();
  8946	        let selected = self.pending_workspace_id.clone().or_else(|| {
  8947	            workspaces.as_ref().and_then(|snapshot| {
  8948	                sessions.as_ref().and_then(|list| {
  8949	                    active.as_ref().and_then(|session| {
  8950	                        workspace_location_for_session(snapshot, list, session)
  8951	                            .map(|(workspace_id, _)| workspace_id)
  8952	                    })
  8953	                })
  8954	            })
  8955	        });
  8956	        let choices = workspaces
  8957	            .map(|snapshot| {
  8958	                snapshot
  8959	                    .items
  8960	                    .iter()
  8961	                    .map(|workspace| WorkspaceChoice {
  8962	                        id: workspace.workspace_id.clone(),
  8963	                        title: workspace.title.clone(),
  8964	                        path: workspace.path.clone(),
  8965	                        selected: selected.as_deref() == Some(workspace.workspace_id.as_str()),
  8966	                    })
  8967	                    .collect()
  8968	            })
  8969	            .unwrap_or_default();
  8970	        (choices, selected)
  8971	    }
  8972	
  8973	    fn toggle_workspace_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
  8974	        if self.workspace_picker_open {
  8975	            self.close_workspace_picker(cx);
  8976	            return;
  8977	        }
  8978	        let (choices, selected) = self.workspace_choice_projection(cx);
  8979	        let picker = cx
  8980	            .new(|cx| WorkspacePicker::new(choices, selected.as_deref(), true, false, window, cx));
  8981	        let subscription = cx.subscribe(&picker, |this, _, event, cx| {
  8982	            match event {
  8983	                WorkspacePickerEvent::Pick(workspace_id) => {
  8984	                    let workspace_id = workspace_id.clone();
  8985	                    this.pending_workspace_id = Some(workspace_id.clone());
  8986	                    this.close_workspace_picker(cx);
  8987	                    this.start_workspace_session(workspace_id, cx);
  8988	                }
  8989	                WorkspacePickerEvent::AddWorkspace => {
  8990	                    this.close_workspace_picker(cx);
  8991	                    this.add_workspace(cx);
  8992	                }
  8993	                WorkspacePickerEvent::Dismiss => this.close_workspace_picker(cx),
  8994	            }
  8995	            cx.notify();
  8996	        });
  8997	        self.workspace_picker = Some(picker);
  8998	        self.workspace_picker_subscription = Some(subscription);
  8999	        self.workspace_picker_open = true;
  9000	        cx.notify();
  9001	    }
  9002	
  9003	    fn add_workspace(&mut self, cx: &mut Context<Self>) {
  9004	        if self.workspace_action_busy {
  9005	            return;
  9006	        }
  9007	        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
  9008	            return;
  9009	        };
  9010	        self.workspace_action_busy = true;
  9011	        let picker = self.directory_picker.clone();
  9012	        cx.spawn(async move |this, cx| {
  9013	            let picked = picker.pick(cx.clone()).await;
  9014	            let outcome = match picked {
  9015	                Ok(Some(path)) => {
  9016	                    match workspaces
  9017	                        .create(workspace_api::WorkspaceCreateRequest { path })
  9018	                        .await
  9019	                    {
  9020	                        workspace_api::RemoteResult::Ok(value) => Ok(value.workspace.workspace_id),
  9021	                        workspace_api::RemoteResult::Err(error) => {
  9022	                            Err(format!("{}: {}", error.code, error.message))
  9023	                        }
  9024	                    }
  9025	                }
  9026	                Ok(None) => Ok(String::new()),
  9027	                Err(error) => Err(error),
  9028	            };
  9029	            let _ = this.update(cx, |this, cx| {
  9030	                this.workspace_action_busy = false;
  9031	                match outcome {
  9032	                    Ok(workspace_id) if !workspace_id.is_empty() => {
  9033	                        this.start_workspace_session(workspace_id, cx);
  9034	                    }
  9035	                    Ok(_) => {}
  9036	                    Err(error) => {
  9037	                        this.show_workspace_message(error, cx);
  9038	                    }
  9039	                }
  9040	                cx.notify();
  9041	            });
  9042	        })
  9043	        .detach();
  9044	    }
  9045	
  9046	    fn sync_workspace_sessions(&mut self, cx: &mut Context<Self>) {
  9047	        let (active_session_id, active_workspace_hint, sessions, workspaces_model) = {
  9048	            let runtime = self.runtime.read(cx);
  9049	            (
  9050	                runtime.active_session_id.clone(),
  9051	                runtime.active_workspace_hint.clone(),
  9052	                runtime.sessions.clone(),
  9053	                runtime.workspaces.clone(),
  9054	            )
  9055	        };
  9056	        let Some(sessions) = sessions else {
  9057	            return;
  9058	        };
  9059	        if let Some(workspaces) = workspaces_model.as_ref() {
  9060	            self.ensure_workspace_invalidation_pump(&sessions, workspaces, cx);
  9061	        }
  9062	        let api_list = sessions.list_snapshot();
  9063	        let workspace_snapshot = workspaces_model.as_ref().map(|model| model.snapshot());
  9064	        let mut snapshot = project_browser_snapshot(
  9065	            &api_list,
  9066	            workspace_snapshot.as_ref(),
  9067	            &self.workspace_view_store,
  9068	            sessions.search_result_limit,
  9069	            self.workspace_search_request,
  9070	        );
  9071	        snapshot.wide = self.sidebar_open && !self.sidebar_state.collapsed;
  9072	        snapshot.panel_active = self.sidebar_state.active_panel_id.is_some();
  9073	        snapshot.list = ui_session_list(&api_list, active_session_id.as_ref());
  9074	        snapshot.statuses = snapshot
  9075	            .list
  9076	            .by_id
  9077	            .iter()
  9078	            .map(|(id, summary)| {
  9079	                (
  9080	                    id.clone(),
  9081	                    ui_workspace_model::SessionStatus {
  9082	                        running: summary.running,
  9083	                        ..ui_workspace_model::SessionStatus::default()
  9084	                    },
  9085	                )
  9086	            })
  9087	            .collect();
  9088	        if snapshot != self.workspace_snapshot {
  9089	            let workspaces = snapshot.workspaces.clone();
  9090	            self.workspace_snapshot = snapshot;
  9091	            self.workspace_dialogs
  9092	                .update(cx, |dialog, cx| dialog.set_workspaces(workspaces, cx));
  9093	            self.publish_workspace_snapshot(cx);
  9094	        }
  9095	        self.rebind_file_workspace(
  9096	            workspace_snapshot.as_ref(),
  9097	            &api_list,
  9098	            active_session_id.as_ref(),
  9099	            active_workspace_hint.as_ref(),
  9100	            cx,
  9101	        );
  9102	    }
  9103	
  9104	    fn invalidate_file_workspace(&mut self, cx: &mut Context<Self>) {
  9105	        self.file_workspace_generation = self.file_workspace_generation.wrapping_add(1);
  9106	        self.scan_generation = self.scan_generation.wrapping_add(1);
  9107	        self.document_generation = self.document_generation.wrapping_add(1);
  9108	        self.search_generation = self.search_generation.wrapping_add(1);
  9109	        self.scan_pending = false;
  9110	        self.pending_search = None;
  9111	        self.pending_document_load = false;
  9112	        self.base_entries = Vec::new();
  9113	        self.loaded_dirs.clear();
  9114	        self.files_query = String::new();
  9115	        self.selected_file = None;
  9116	        self.operation = None;
  9117	        self.active_preview_id = None;
  9118	        self.preview_tab = TextTabState::default();
  9119	        self.preview_zoom = ZoomPreference::default();
  9120	        self.workspace_truncated = false;
  9121	        self.workspace_status = None;
  9122	        self.files_navigator.update(cx, |view, cx| {
  9123	            view.controller.replace_entries(Vec::new());
  9124	            view.controller.set_query("");
  9125	            view.controller.clear_selection();
  9126	            cx.notify();
  9127	        });
  9128	        self.update_document_snapshot(cx);
  9129	    }
  9130	
  9131	    fn rebind_file_workspace(
  9132	        &mut self,
  9133	        workspace_snapshot: Option<&workspace_api::WorkspaceSnapshot>,
  9134	        sessions: &api::SessionListState,
  9135	        active_session_id: Option<&api::SessionId>,
  9136	        workspace_hint: Option<&WorkspaceSessionHint>,
  9137	        cx: &mut Context<Self>,
  9138	    ) {
  9139	        let target = file_workspace_target_with_hint(
  9140	            workspace_hint,
  9141	            workspace_snapshot,
  9142	            sessions,
  9143	            active_session_id,
  9144	        );
  9145	        let key = match &target {
  9146	            FileWorkspaceTarget::Manual => MANUAL_FILE_WORKSPACE_KEY.to_owned(),
  9147	            FileWorkspaceTarget::Rooted { key, .. } => key.clone(),
  9148	            FileWorkspaceTarget::Unresolved => UNRESOLVED_FILE_WORKSPACE_KEY.to_owned(),
  9149	        };
  9150	        if self.file_workspace_key.as_deref() == Some(key.as_str()) {
  9151	            return;
  9152	        }
  9153	        let binding = match target {
  9154	            FileWorkspaceTarget::Manual => Some(self.manual_workspace.clone()),
  9155	            FileWorkspaceTarget::Rooted { path, .. } => Some(WorkspaceBackend::for_root(&path)),
  9156	            FileWorkspaceTarget::Unresolved => None,
  9157	        };
  9158	
  9159	        self.invalidate_file_workspace(cx);
  9160	        self.file_workspace_key = Some(key);
  9161	        match binding {
  9162	            Some(Ok(backend)) => {
  9163	                *self.open_path_cell.borrow_mut() = Some(backend.root().display().to_string());
  9164	                self.workspace = Some(backend);
  9165	                self.workspace_error = None;
  9166	            }
  9167	            Some(Err(error)) => {
  9168	                *self.open_path_cell.borrow_mut() = None;
  9169	                self.workspace = None;
  9170	                self.workspace_error = Some(error);
  9171	            }
  9172	            None => {
  9173	                *self.open_path_cell.borrow_mut() = None;
  9174	                self.workspace = None;
  9175	                self.workspace_error = None;
  9176	            }
  9177	        }
  9178	        self.update_open_target(cx);
  9179	        if self.workspace.is_some() {
  9180	            self.refresh_workspace(cx);
  9181	        }
  9182	        cx.notify();
  9183	    }
  9184	
  9185	    fn publish_workspace_snapshot(&mut self, cx: &mut Context<Self>) {
  9186	        self.workspace_dirty = true;
  9187	        cx.notify();
  9188	    }
  9189	
  9190	    /// Show one bounded Workspace notice. A newer gesture replaces the older
  9191	    /// string rather than accumulating toast history in the shell.
  9192	    fn show_workspace_message(&mut self, message: String, cx: &mut Context<Self>) {
  9193	        self.workspace_notice = Some(message);
  9194	        self.workspace_notice_generation = self.workspace_notice_generation.wrapping_add(1);
  9195	        let generation = self.workspace_notice_generation;
  9196	        self.workspace_notice_timer = Some(cx.spawn(async move |this, cx| {
  9197	            Timer::after(Duration::from_secs(4)).await;
  9198	            let _ = this.update(cx, |this, cx| {
  9199	                if this.workspace_notice_generation == generation {
  9200	                    this.workspace_notice = None;
  9201	                    cx.notify();
  9202	                }
  9203	            });
  9204	        }));
  9205	        cx.notify();
  9206	    }
  9207	
  9208	    fn set_workspace_group_expanded(&mut self, key: &str, expanded: bool, cx: &mut Context<Self>) {
  9209	        self.workspace_view_store.set_group_expanded(key, expanded);
  9210	        self.publish_workspace_snapshot(cx);
  9211	    }
  9212	
  9213	    /// Bridge Session-catalog and Workspace-model invalidations into window
  9214	    /// renders. Both models notify synchronously from whichever task commits
  9215	    /// the mutation, so the listeners only wake a coalescing pump that renders
  9216	    /// at most one frame per 50ms quantum. The registrations die with the
  9217	    /// app-lifetime models; the key tracks instance replacement across backend
  9218	    /// reconnects so a fresh pair re-arms the pump exactly once.
  9219	    fn ensure_workspace_invalidation_pump(
  9220	        &mut self,
  9221	        sessions: &Arc<ClientSessions>,
  9222	        workspaces: &Arc<ClientWorkspaceModel>,
  9223	        cx: &mut Context<Self>,
  9224	    ) {
  9225	        let key = Arc::as_ptr(workspaces) as usize;
  9226	        if self.workspace_invalidation_key == key {
  9227	            return;
  9228	        }
  9229	        self.workspace_invalidation_key = key;
  9230	        // Capacity-one coalescing channel: the receiver drains every queued
  9231	        // notification into one `cx.notify()`, so a notification already
  9232	        // pending makes further sends redundant. The bounded queue keeps
  9233	        // recurrent model callbacks from accumulating without a count limit.
  9234	        let (tx, mut rx) = tokio::sync::mpsc::channel::<()>(1);
  9235	        let session_tx = tx.clone();
  9236	        let sessions_unsubscriber = sessions.subscribe_list(Arc::new(move || {
  9237	            let _ = session_tx.try_send(());
  9238	        }));
  9239	        // The disposer only runs when called; dropping it keeps the
  9240	        // registration for the model's app lifetime.
  9241	        drop(sessions_unsubscriber);
  9242	        let workspace_unsubscriber = workspaces.subscribe(Arc::new(move || {
  9243	            let _ = tx.try_send(());
  9244	        }));
  9245	        drop(workspace_unsubscriber);
  9246	        cx.spawn(async move |entity, cx| {
  9247	            while rx.recv().await.is_some() {
  9248	                Timer::after(Duration::from_millis(50)).await;
  9249	                while rx.try_recv().is_ok() {}
  9250	                if entity.update(cx, |_, cx| cx.notify()).is_err() {
  9251	                    break;
  9252	                }
  9253	            }
  9254	        })
  9255	        .detach();
  9256	    }
  9257	
  9258	    // ---- Workspace session row actions (WTB-004) ---------------------------
  9259	
  9260	    fn show_workspace_notice(&mut self, notice: RowToast, cx: &mut Context<Self>) {
  9261	        self.workspace_toast_seq = self.workspace_toast_seq.wrapping_add(1);
  9262	        let state = notice.at_seq(self.workspace_toast_seq);
  9263	        let filter_visible =
  9264	            self.workspace_view_store.state().archived_filter != ArchivedFilter::Default;
  9265	        self.workspace_toast
  9266	            .update(cx, |toast, cx| toast.show(state, filter_visible, cx));
  9267	    }
  9268	
  9269	    fn open_session_or_archived_notice(&mut self, session_id: &str, cx: &mut Context<Self>) {
  9270	        let archived = self
  9271	            .runtime
  9272	            .read(cx)
  9273	            .workspaces
  9274	            .as_ref()
  9275	            .is_some_and(|workspaces| {
  9276	                workspaces
  9277	                    .snapshot()
  9278	                    .archived_session_ids
  9279	                    .iter()
  9280	                    .any(|id| id == session_id)
  9281	            });
  9282	        if archived {
  9283	            self.show_workspace_notice(RowToast::ArchivedNotOpenable, cx);
  9284	        } else {
  9285	            self.select_workspace_session(session_id, cx);
  9286	        }
  9287	    }
  9288	
  9289	    fn pin_workspace_session(&mut self, session_id: &str, pinned: bool, cx: &mut Context<Self>) {
  9290	        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
  9291	            return;
  9292	        };
  9293	        let id = session_id.to_owned();
  9294	        cx.spawn(async move |this, cx| {
  9295	            let result = if pinned {
  9296	                workspaces.pin_session(id.clone()).await
  9297	            } else {
  9298	                workspaces.unpin_session(id.clone()).await
  9299	            };
  9300	            match result {
  9301	                workspace_api::RemoteResult::Ok(_) if pinned => {
  9302	                    let _ = this.update(cx, |this, cx| {
  9303	                        this.apply_pin_order(&id, cx);
  9304	                    });
  9305	                }
  9306	                workspace_api::RemoteResult::Ok(_) => {}
  9307	                workspace_api::RemoteResult::Err(error) => {
  9308	                    eprintln!(
  9309	                        "dsh-gpui: session pin toggle rejected: {}: {}",
  9310	                        error.code, error.message
  9311	                    );
  9312	                    let _ = this.update(cx, |this, cx| {
  9313	                        this.show_workspace_notice(
  9314	                            if pinned {
  9315	                                RowToast::PinFailed
  9316	                            } else {
  9317	                                RowToast::UnpinFailed
  9318	                            },
  9319	                            cx,
  9320	                        );
  9321	                    });
  9322	                }
  9323	            }
  9324	        })
  9325	        .detach();
  9326	    }
  9327	
  9328	    fn apply_pin_order(&mut self, session_id: &str, cx: &mut Context<Self>) {
  9329	        let runtime = self.runtime.read(cx);
  9330	        let (Some(sessions), Some(workspaces)) =
  9331	            (runtime.sessions.as_ref(), runtime.workspaces.as_ref())
  9332	        else {
  9333	            return;
  9334	        };
  9335	        let list = ui_session_list(&sessions.list_snapshot(), None);
  9336	        let workspace_snapshot = workspaces.snapshot();
  9337	        let workspace_views = ui_workspace_views(&workspace_snapshot);
  9338	        let row_state = dsh_client_ui_workspace::units::u163a::tree::SessionRowState {
  9339	            pinned_session_ids: workspace_snapshot.pinned_session_ids.clone(),
  9340	            archived_session_ids: workspace_snapshot.archived_session_ids.clone(),
  9341	            archived_filter: self.workspace_view_store.state().archived_filter,
  9342	        };
  9343	        let source = pin_order_source(&workspace_views, &list, row_state);
  9344	        let accounts = pin_order_accounts(&workspace_views, session_id);
  9345	        self.workspace_view_store
  9346	            .pin_session_order(session_id, &accounts, &source);
  9347	        self.publish_workspace_snapshot(cx);
  9348	    }
  9349	
  9350	    fn archive_workspace_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
  9351	        let runtime = self.runtime.read(cx);
  9352	        let (Some(workspaces), Some(sessions)) =
  9353	            (runtime.workspaces.clone(), runtime.sessions.clone())
  9354	        else {
  9355	            return;
  9356	        };
  9357	        let id = session_id.to_owned();
  9358	        cx.spawn(async move |this, cx| {
  9359	            match workspaces.archive_session(id.clone(), false).await {
  9360	                workspace_api::RemoteResult::Ok(_) => {
  9361	                    let _ = this.update(cx, |this, cx| {
  9362	                        this.show_workspace_notice(
  9363	                            RowToast::Archived {
  9364	                                session_id: id.clone(),
  9365	                                message: None,
  9366	                                tone: None,
  9367	                            },
  9368	                            cx,
  9369	                        );
  9370	                    });
  9371	                }
  9372	                workspace_api::RemoteResult::Err(error) => {
  9373	                    if error.code == "workspace/session-active" {
  9374	                        let activity = error
  9375	                            .details
  9376	                            .get("activity")
  9377	                            .cloned()
  9378	                            .and_then(|value| {
  9379	                                serde_json::from_value::<Vec<workspace_api::SessionActivity>>(
  9380	                                    value,
  9381	                                )
  9382	                                .ok()
  9383	                            })
  9384	                            .unwrap_or_default()
  9385	                            .into_iter()
  9386	                            .map(|entry| {
  9387	                                dsh_client_ui_workspace::units::u163b::contract::SessionActivity {
  9388	                                    kind: entry.kind,
  9389	                                    items: entry
  9390	                                        .items
  9391	                                        .unwrap_or_default()
  9392	                                        .into_iter()
  9393	                                        .map(|item| {
  9394	                                            dsh_client_ui_workspace::units::u163b::contract::SessionActivityItem {
  9395	                                                id: item.id,
  9396	                                                label: item.label,
  9397	                                            }
  9398	                                        })
  9399	                                        .collect(),
  9400	                                }
  9401	                            })
  9402	                            .collect();
  9403	                        let list = sessions.list_snapshot();
  9404	                        let title = list
  9405	                            .by_id
  9406	                            .get(&api::SessionId::new(id.clone()))
  9407	                            .map(|summary| summary.display_title.clone())
  9408	                            .unwrap_or_else(|| id.clone());
  9409	                        let _ = this.update(cx, |this, cx| {
  9410	                            this.archive_confirm_dialog.update(cx, |dialog, cx| {
  9411	                                dialog.open(
  9412	                                    &SessionArchiveConfirmRequest {
  9413	                                        session_id: id.clone(),
  9414	                                        display_title: title,
  9415	                                        activity,
  9416	                                    },
  9417	                                    cx,
  9418	                                )
  9419	                            });
  9420	                        });
  9421	                    } else {
  9422	                        eprintln!(
  9423	                            "dsh-gpui: session archive rejected: {}: {}",
  9424	                            error.code, error.message
  9425	                        );
  9426	                    }
  9427	                }
  9428	            }
  9429	        })
  9430	        .detach();
  9431	    }
  9432	
  9433	    fn stop_and_archive_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
  9434	        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
  9435	            return;
  9436	        };
  9437	        let id = session_id.to_owned();
  9438	        cx.spawn(
  9439	            async move |this, cx| match workspaces.archive_session(id.clone(), true).await {
  9440	                workspace_api::RemoteResult::Ok(_) => {
  9441	                    let _ = this.update(cx, |this, cx| {
  9442	                        this.archive_confirm_dialog
  9443	                            .update(cx, |dialog, cx| dialog.hop_resolved(cx));
  9444	                        this.show_workspace_notice(
  9445	                            RowToast::StoppedAndArchived {
  9446	                                session_id: id.clone(),
  9447	                                message: None,
  9448	                                tone: None,
  9449	                            },
  9450	                            cx,
  9451	                        );
  9452	                    });
  9453	                }
  9454	                workspace_api::RemoteResult::Err(error) => {
  9455	                    let message = format!("{}: {}", error.code, error.message);
  9456	                    let _ = this.update(cx, |this, cx| {
  9457	                        this.archive_confirm_dialog
  9458	                            .update(cx, |dialog, cx| dialog.hop_rejected(message, cx));
  9459	                    });
  9460	                }
  9461	            },
  9462	        )
  9463	        .detach();
  9464	    }
  9465	
  9466	    fn unarchive_workspace_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
  9467	        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
  9468	            return;
  9469	        };
  9470	        let id = session_id.to_owned();
  9471	        cx.spawn(async move |_, _| {
  9472	            if let workspace_api::RemoteResult::Err(error) =
  9473	                workspaces.unarchive_session(id.clone()).await
  9474	            {
  9475	                eprintln!(
  9476	                    "dsh-gpui: session unarchive rejected: {}: {}",
  9477	                    error.code, error.message
  9478	                );
  9479	            }
  9480	        })
  9481	        .detach();
  9482	    }
  9483	
  9484	    fn confirm_session_rename(&mut self, session_id: &str, title: &str, cx: &mut Context<Self>) {
  9485	        let Some(sessions) = self.runtime.read(cx).sessions.clone() else {
  9486	            return;
  9487	        };
  9488	        let id = api::SessionId::new(session_id);
  9489	        let title = title.to_owned();
  9490	        cx.spawn(async move |this, cx| {
  9491	            let result: Result<(), String> = async {
  9492	                if let Some(binding) = sessions.binding(&id) {
  9493	                    return match binding.session.rename(title.clone()).await {
  9494	                        api::RemoteResult::Ok(_) => Ok(()),
  9495	                        api::RemoteResult::Err(failure) => {
  9496	                            Err(format!("{}: {}", failure.code, failure.message))
  9497	                        }
  9498	                    };
  9499	                }
  9500	                let reference = sessions
  9501	                    .retain(
  9502	                        SessionTarget::Session(id.clone()),
  9503	                        "workspaceOperation",
  9504	                        vec![],
  9505	                        Some(false),
  9506	                        None,
  9507	                    )
  9508	                    .map_err(|error| error.to_string())?;
  9509	                let outcome = match reference.binding() {
  9510	                    Ok(binding) => match binding.session.rename(title.clone()).await {
  9511	                        api::RemoteResult::Ok(_) => Ok(()),
  9512	                        api::RemoteResult::Err(failure) => {
  9513	                            Err(format!("{}: {}", failure.code, failure.message))
  9514	                        }
  9515	                    },
  9516	                    Err(error) => Err(error.to_string()),
  9517	                };
  9518	                reference.release();
  9519	                outcome
  9520	            }
  9521	            .await;
  9522	            let _ = this.update(cx, |this, cx| match result {
  9523	                Ok(()) => {
  9524	                    this.session_rename_dialog
  9525	                        .update(cx, |dialog, cx| dialog.hop_resolved(cx));
  9526	                }
  9527	                Err(message) => {
  9528	                    this.session_rename_dialog
  9529	                        .update(cx, |dialog, cx| dialog.hop_rejected(message, cx));
  9530	                }
  9531	            });
  9532	        })
  9533	        .detach();
  9534	    }
  9535	
  9536	    fn fork_workspace_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
  9537	        let runtime = self.runtime.read(cx);
  9538	        let (Some(sessions), Some(terminals)) =
  9539	            (runtime.sessions.clone(), runtime.terminals.clone())
  9540	        else {
  9541	            return;
  9542	        };
  9543	        let runtime_entity = self.runtime.clone();
  9544	        let id = api::SessionId::new(session_id);
  9545	        let source_id = session_id.to_owned();
  9546	        cx.spawn(async move |this, cx| {
  9547	            match sessions
  9548	                .fork(id.clone(), None, true, Some(false), None)
  9549	                .await
  9550	            {
  9551	                Ok(child_id) => {
  9552	                    let _ = cx.update(|cx| {
  9553	                        install_session_runtime(
  9554	                            runtime_entity,
  9555	                            sessions,
  9556	                            terminals,
  9557	                            child_id,
  9558	                            None,
  9559	                            cx,
  9560	                        )
  9561	                    });
  9562	                }
  9563	                Err(error) => {
  9564	                    if error.rpc_error.code == "session/migration-required" {
  9565	                        let _ = this.update(cx, |this, cx| {
  9566	                            this.show_workspace_notice(
  9567	                                RowToast::ForkRequiresOpen {
  9568	                                    session_id: source_id.clone(),
  9569	                                },
  9570	                                cx,
  9571	                            );
  9572	                        });
  9573	                    } else {
  9574	                        eprintln!(
  9575	                            "dsh-gpui: session fork rejected: {}: {}",
  9576	                            error.rpc_error.code, error.rpc_error.message
  9577	                        );
  9578	                    }
  9579	                }
  9580	            }
  9581	        })
  9582	        .detach();
  9583	    }
  9584	
  9585	    fn insert_workspace_before(
  9586	        &mut self,
  9587	        workspace_id: String,
  9588	        anchor: Option<String>,
  9589	        cx: &mut Context<Self>,
  9590	    ) {
  9591	        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
  9592	            return;
  9593	        };
  9594	        cx.spawn(async move |_, _| {
  9595	            if let workspace_api::RemoteResult::Err(error) =
  9596	                workspaces.insert_before(workspace_id, anchor).await
  9597	            {
  9598	                eprintln!(
  9599	                    "dsh-gpui: workspace reorder rejected: {}: {}",
  9600	                    error.code, error.message
  9601	                );
  9602	            }
  9603	        })
  9604	        .detach();
  9605	    }
  9606	
  9607	    fn search_workspace_sessions(&mut self, query: &str, cx: &mut Context<Self>) {
  9608	        let Some(sessions) = self.runtime.read(cx).sessions.clone() else {
  9609	            return;
  9610	        };
  9611	        if let Some(cancel) = self.workspace_search_cancel.take() {
  9612	            cancel.cancel();
  9613	        }
  9614	        let cancel = api::CancelToken::new();
  9615	        self.workspace_search_cancel = Some(cancel.clone());
  9616	        let query = query.to_owned();
  9617	        let browser = self.workspace_browser.clone();
  9618	        let handle = self.runtime_handle.clone();
  9619	        let (tx, rx) = tokio::sync::oneshot::channel();
  9620	        handle.spawn(async move {
  9621	            let result = sessions.search(query.clone(), cancel).await;
  9622	            let _ = tx.send((query, result));
  9623	        });
  9624	        cx.spawn(async move |_, cx| {
  9625	            let Ok((query, result)) = rx.await else {
  9626	                return;
  9627	            };
  9628	            let _ = browser.update(cx, |browser, cx| match result {
  9629	                Ok(value) => browser.complete_remote_search(
  9630	                    &query,
  9631	                    ui_workspace_model::ContentSearchPage {
  9632	                        items: value
  9633	                            .items
  9634	                            .into_iter()
  9635	                            .map(|item| ui_workspace_model::SessionSearchResultItem {
  9636	                                session_id: item.session_id.to_string(),
  9637	                                snippet: item.snippet,
  9638	                            })
  9639	                            .collect(),
  9640	                        has_more: value.has_more,
  9641	                    },
  9642	                    cx,
  9643	                ),
  9644	                Err(_) => browser.fail_remote_search(&query, cx),
  9645	            });
  9646	        })
  9647	        .detach();
  9648	    }
  9649	
  9650	    fn run_workspace_content_search(&mut self, query: String, cx: &mut Context<Self>) {
  9651	        let Some(sessions) = self.runtime.read(cx).sessions.clone() else {
  9652	            return;
  9653	        };
  9654	        let browser = self.workspace_browser.clone();
  9655	        cx.spawn(async move |_, cx| {
  9656	            let result = sessions
  9657	                .search(query.clone(), api::CancelToken::new())
  9658	                .await;
  9659	            let _ = browser.update(cx, |browser, cx| match result {
  9660	                api::RemoteResult::Ok(value) => {
  9661	                    browser.complete_remote_search(
  9662	                        &query,
  9663	                        ui_workspace_model::ContentSearchPage {
  9664	                            items: value
  9665	                                .items
  9666	                                .into_iter()
  9667	                                .map(|item| ui_workspace_model::SessionSearchResultItem {
  9668	                                    session_id: item.session_id.as_str().to_owned(),
  9669	                                    snippet: item.snippet,
  9670	                                })
  9671	                                .collect(),
  9672	                            has_more: value.has_more,
  9673	                        },
  9674	                        cx,
  9675	                    );
  9676	                }
  9677	                api::RemoteResult::Err(_) => browser.fail_remote_search(&query, cx),
  9678	            });
  9679	        })
  9680	        .detach();
  9681	    }
  9682	
  9683	    fn handle_workspace_browser_event(
  9684	        &mut self,
  9685	        event: WorkspaceBrowserEvent,
  9686	        cx: &mut Context<Self>,
  9687	    ) {
  9688	        match event {
  9689	            WorkspaceBrowserEvent::OpenSession(session) => {
  9690	                self.select_workspace_session(&session, cx);
  9691	            }
  9692	            WorkspaceBrowserEvent::NotifyArchivedNotOpenable => {
  9693	                self.show_workspace_notice(RowToast::ArchivedNotOpenable, cx);
  9694	            }
  9695	            WorkspaceBrowserEvent::SetGroupExpanded { key, expanded } => {
  9696	                self.set_workspace_group_expanded(&key, expanded, cx);
  9697	            }
  9698	            WorkspaceBrowserEvent::SetSessionOrder { account_key, order } => {
  9699	                let initial = self
  9700	                    .workspace_view_store
  9701	                    .state()
  9702	                    .session_order_by_account
  9703	                    .clone();
  9704	                self.workspace_view_store
  9705	                    .set_session_order(account_key, order, &initial);
  9706	                self.publish_workspace_snapshot(cx);
  9707	            }
  9708	            WorkspaceBrowserEvent::InsertWorkspaceBefore {
  9709	                workspace_id,
  9710	                anchor,
  9711	            } => {
  9712	                self.insert_workspace_before(workspace_id, anchor, cx);
  9713	            }
  9714	            WorkspaceBrowserEvent::StartSession(workspace_id) => {
  9715	                self.start_workspace_session(workspace_id, cx);
  9716	            }
  9717	            WorkspaceBrowserEvent::RequestSearch => {
  9718	                self.workspace_search_request = self.workspace_search_request.wrapping_add(1);
  9719	                self.publish_workspace_snapshot(cx);
  9720	            }
  9721	            WorkspaceBrowserEvent::RequestAddWorkspace => self.add_workspace(cx),
  9722	            WorkspaceBrowserEvent::CloseAddWorkspace => {}
  9723	            WorkspaceBrowserEvent::ExpandSidebar => {
  9724	                self.sidebar_open = true;
  9725	                if self.sidebar_state.collapsed {
  9726	                    self.sidebar_state.toggle_collapsed();
  9727	                }
  9728	                cx.notify();
  9729	            }
  9730	            WorkspaceBrowserEvent::RemoteSearchRequested(query) => {
  9731	                self.run_workspace_content_search(query, cx);
  9732	            }
  9733	            WorkspaceBrowserEvent::UnarchiveSession(session_id) => {
  9734	                self.unarchive_workspace_session(&session_id, cx);
  9735	            }
  9736	            WorkspaceBrowserEvent::ArchiveSession(session_id) => {
  9737	                self.archive_workspace_session(&session_id, cx);
  9738	            }
  9739	            WorkspaceBrowserEvent::PinSession(session_id) => {
  9740	                self.pin_workspace_session(&session_id, true, cx);
  9741	            }
  9742	            WorkspaceBrowserEvent::UnpinSession(session_id) => {
  9743	                self.pin_workspace_session(&session_id, false, cx);
  9744	            }
  9745	            WorkspaceBrowserEvent::RenameWorkspaceRequest {
  9746	                workspace_id,
  9747	                display_title,
  9748	            } => {
  9749	                let stored_title = self
  9750	                    .workspace_snapshot
  9751	                    .workspaces
  9752	                    .iter()
  9753	                    .find(|workspace| workspace.workspace_id == workspace_id)
  9754	                    .map(|workspace| workspace.title.clone())
  9755	                    .unwrap_or_else(|| display_title.clone());
  9756	                self.workspace_dialogs.update(cx, |dialog, cx| {
  9757	                    dialog.set_workspaces(self.workspace_snapshot.workspaces.clone(), cx);
  9758	                    dialog.open(
  9759	                        &WorkspaceActionRequest {
  9760	                            action: WorkspaceActionKind::Rename,
  9761	                            workspace_id,
  9762	                            display_title,
  9763	                            stored_title,
  9764	                        },
  9765	                        cx,
  9766	                    );
  9767	                });
  9768	            }
  9769	            WorkspaceBrowserEvent::DeleteWorkspaceRequest {
  9770	                workspace_id,
  9771	                display_title,
  9772	            } => {
  9773	                let stored_title = self
  9774	                    .workspace_snapshot
  9775	                    .workspaces
  9776	                    .iter()
  9777	                    .find(|workspace| workspace.workspace_id == workspace_id)
  9778	                    .map(|workspace| workspace.title.clone())
  9779	                    .unwrap_or_else(|| display_title.clone());
  9780	                self.workspace_dialogs.update(cx, |dialog, cx| {
  9781	                    dialog.set_workspaces(self.workspace_snapshot.workspaces.clone(), cx);
  9782	                    dialog.open(
  9783	                        &WorkspaceActionRequest {
  9784	                            action: WorkspaceActionKind::Delete,
  9785	                            workspace_id,
  9786	                            display_title,
  9787	                            stored_title,
  9788	                        },
  9789	                        cx,
  9790	                    );
  9791	                });
  9792	            }
  9793	            WorkspaceBrowserEvent::RevealWorkspace { path, .. } => {
  9794	                let source = self.open_toast_source.clone();
  9795	                cx.spawn(async move |_, _| {
  9796	                    let outcome = open_target_path(&path, OpenTargetOperation::Reveal).await;
  9797	                    source.report(outcome);
  9798	                })
  9799	                .detach();
  9800	            }
  9801	            WorkspaceBrowserEvent::RenameSessionRequest {
  9802	                session_id,
  9803	                current_title,
  9804	            } => {
  9805	                self.session_rename_dialog.update(cx, |dialog, cx| {
  9806	                    dialog.open(
  9807	                        &SessionRenameTarget {
  9808	                            session_id,
  9809	                            current_title,
  9810	                        },
  9811	                        cx,
  9812	                    )
  9813	                });
  9814	            }
  9815	            WorkspaceBrowserEvent::SetGroupBy(mode) => {
  9816	                self.workspace_view_store.set_group_by(mode);
  9817	                self.publish_workspace_snapshot(cx);
  9818	            }
  9819	            WorkspaceBrowserEvent::SetOrderBy(mode) => {
  9820	                let initial = self
  9821	                    .workspace_view_store
  9822	                    .state()
  9823	                    .session_order_by_account
  9824	                    .clone();
  9825	                self.workspace_view_store.set_order_by(mode, &initial);
  9826	                self.publish_workspace_snapshot(cx);
  9827	            }
  9828	            WorkspaceBrowserEvent::SetArchivedFilter(filter) => {
  9829	                self.workspace_view_store.set_archived_filter(filter);
  9830	                self.publish_workspace_snapshot(cx);
  9831	            }
  9832	            WorkspaceBrowserEvent::RetainAccountKeys(keys) => {
  9833	                self.workspace_view_store.retain_account_keys(&keys);
  9834	            }
  9835	            WorkspaceBrowserEvent::SyncSessionOrders(orders) => {
  9836	                self.workspace_view_store.sync_session_orders(&orders);
  9837	            }
  9838	            WorkspaceBrowserEvent::CopySessionId(session_id) => {
  9839	                cx.write_to_clipboard(ClipboardItem::new_string(session_id));
  9840	                self.show_workspace_notice(RowToast::SessionIdCopied, cx);
  9841	            }
  9842	            WorkspaceBrowserEvent::ForkSession(session_id) => {
  9843	                self.fork_workspace_session(&session_id, cx);
  9844	            }
  9845	        }
  9846	    }
  9847	
  9848	    fn set_workspace_order_by(&mut self, mode: SessionOrderBy, cx: &mut Context<Self>) {
  9849	        let initial_orders = active_browser_session_orders(&self.workspace_snapshot);
  9850	        self.workspace_view_store
  9851	            .set_order_by(mode, &initial_orders);
  9852	        self.sync_workspace_sessions(cx);
  9853	    }
  9854	
  9855	    fn set_workspace_session_order(
  9856	        &mut self,
  9857	        account_key: &str,
  9858	        order: &[String],
  9859	        cx: &mut Context<Self>,
  9860	    ) {
  9861	        let initial_orders = active_browser_session_orders(&self.workspace_snapshot);
  9862	        self.workspace_view_store.set_session_order(
  9863	            account_key.to_owned(),
  9864	            order.to_vec(),
  9865	            &initial_orders,
  9866	        );
  9867	        self.sync_workspace_sessions(cx);
  9868	    }
  9869	
  9870	    fn move_workspace(&mut self, workspace_id: &str, anchor: Option<&str>, cx: &mut Context<Self>) {
  9871	        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
  9872	            return;
  9873	        };
  9874	        let workspace_id = workspace_id.to_owned();
  9875	        let before_workspace_id = anchor.map(str::to_owned);
  9876	        self.runtime_handle.spawn(async move {
  9877	            if let workspace_api::RemoteResult::Err(error) = workspaces
  9878	                .insert_before(workspace_id, before_workspace_id)
  9879	                .await
  9880	            {
  9881	                eprintln!("workspace move failed: {}: {}", error.code, error.message);
  9882	            }
  9883	        });
  9884	    }
  9885	
  9886	    fn confirm_workspace_rename(
  9887	        &mut self,
  9888	        workspace_id: &str,
  9889	        title: &str,
  9890	        cx: &mut Context<Self>,
  9891	    ) {
  9892	        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
  9893	            return;
  9894	        };
  9895	        let workspace_id = workspace_id.to_owned();
  9896	        let title = title.to_owned();
  9897	        cx.spawn(async move |this, cx| {
  9898	            let result = workspaces.rename(workspace_id, title).await;
  9899	            let outcome = match result {
  9900	                workspace_api::RemoteResult::Ok(_) => Ok(()),
  9901	                workspace_api::RemoteResult::Err(error) => {
  9902	                    Err(format!("{}: {}", error.code, error.message))
  9903	                }
  9904	            };
  9905	            let _ = this.update(cx, |this, cx| match outcome {
  9906	                Ok(()) => this
  9907	                    .workspace_dialogs
  9908	                    .update(cx, |dialog, cx| dialog.rename_resolved(cx)),
  9909	                Err(message) => this
  9910	                    .workspace_dialogs
  9911	                    .update(cx, |dialog, cx| dialog.rename_rejected(message, cx)),
  9912	            });
  9913	        })
  9914	        .detach();
  9915	    }
  9916	
  9917	    fn confirm_workspace_delete(&mut self, workspace_id: &str, cx: &mut Context<Self>) {
  9918	        let Some(workspaces) = self.runtime.read(cx).workspaces.clone() else {
  9919	            return;
  9920	        };
  9921	        let workspace_id = workspace_id.to_owned();
  9922	        cx.spawn(async move |this, cx| {
  9923	            let result = workspaces.delete(workspace_id).await;
  9924	            let outcome = match result {
  9925	                workspace_api::RemoteResult::Ok(_) => Ok(()),
  9926	                workspace_api::RemoteResult::Err(error) => {
  9927	                    Err(format!("{}: {}", error.code, error.message))
  9928	                }
  9929	            };
  9930	            let _ = this.update(cx, |this, cx| match outcome {
  9931	                Ok(()) => this
  9932	                    .workspace_dialogs
  9933	                    .update(cx, |dialog, cx| dialog.delete_committed(cx)),
  9934	                Err(message) => this
  9935	                    .workspace_dialogs
  9936	                    .update(cx, |dialog, cx| dialog.delete_rejected(message, cx)),
  9937	            });
  9938	        })
  9939	        .detach();
  9940	    }
  9941	
  9942	    fn rename_workspace_session(
  9943	        &mut self,
  9944	        session_id: &str,
  9945	        current_title: &str,
  9946	        cx: &mut Context<Self>,
  9947	    ) {
  9948	        self.session_rename_dialog.update(cx, |dialog, cx| {
  9949	            dialog.open(
  9950	                &SessionRenameTarget {
  9951	                    session_id: session_id.to_owned(),
  9952	                    current_title: current_title.to_owned(),
  9953	                },
  9954	                cx,
  9955	            );
  9956	        });
  9957	    }
  9958	
  9959	    fn select_workspace_session(&mut self, session: &str, cx: &mut Context<Self>) {
  9960	        self.composer_stats_open = ComposerStatsOpen::default();
  9961	        self.usage_open_turns.clear();
  9962	        self.copied_turn = None;
  9963	        self.publish_workspace_snapshot(cx);
  9964	        let runtime_state = self.runtime.read(cx);
  9965	        let Some((sessions, terminals)) = runtime_state
  9966	            .sessions
  9967	            .clone()
  9968	            .zip(runtime_state.terminals.clone())
  9969	        else {
  9970	            return;
  9971	        };
  9972	        let runtime_entity = self.runtime.clone();
  9973	        let session_id = api::SessionId::new(session);
  9974	        cx.spawn(async move |_, cx| {
  9975	            let _ = cx.update(|cx| {
  9976	                install_session_runtime(runtime_entity, sessions, terminals, session_id, None, cx)
  9977	            });
  9978	        })
  9979	        .detach();
  9980	    }
  9981	
  9982	    fn new_session(&mut self, _: &NewSession, window: &mut Window, cx: &mut Context<Self>) {
  9983	        self.reset_session(cx);
  9984	        let focus = self.composer.read(cx).editor().read(cx).focus_handle(cx);
  9985	        window.focus(&focus);
  9986	        cx.notify();
  9987	    }
  9988	
  9989	    fn branch_turn_at(
  9990	        &mut self,
  9991	        at_seq: u64,
  9992	        parent_message_id: Option<String>,
  9993	        cx: &mut Context<Self>,
  9994	    ) {
  9995	        let (sessions, terminals, source_session_id) = {
  9996	            let runtime = self.runtime.read(cx);
  9997	            (
  9998	                runtime.sessions.clone(),
  9999	                runtime.terminals.clone(),
 10000	                runtime.active_session_id.clone(),
 10001	            )
 10002	        };
 10003	        let (Some(sessions), Some(terminals), Some(source_session_id)) =
 10004	            (sessions, terminals, source_session_id)
 10005	        else {
 10006	            self.runtime.update(cx, |runtime, cx| {
 10007	                runtime.error = Some("Session fork is unavailable until the host connects".into());
 10008	                cx.notify();
 10009	            });
 10010	            return;
 10011	        };
 10012	        let plan = fork_at_plan(
 10013	            source_session_id.as_str(),
 10014	            at_seq,
 10015	            parent_message_id.as_deref(),
 10016	        );
 10017	        let at_seq = i64::try_from(plan.at_seq).unwrap_or(i64::MAX);
 10018	        let shell_entity = cx.entity();
 10019	        let runtime_entity = self.runtime.clone();
 10020	        cx.spawn(async move |_, cx| {
 10021	            let result = sessions
 10022	                .fork(
 10023	                    source_session_id,
 10024	                    Some(at_seq),
 10025	                    plan.increase_title,
 10026	                    None,
 10027	                    None,
 10028	                )
 10029	                .await;
 10030	            match result {
 10031	                Ok(child_id) => {
 10032	                    let _ = shell_entity.update(cx, |this, cx| {
 10033	                        this.publish_workspace_snapshot(cx);
 10034	                        install_session_runtime(
 10035	                            runtime_entity.clone(),
 10036	                            sessions.clone(),
 10037	                            terminals.clone(),
 10038	                            child_id,
 10039	                            None,
 10040	                            cx,
 10041	                        );
 10042	                    });
 10043	                }
 10044	                Err(error) => {
 10045	                    let _ = runtime_entity.update(cx, |runtime, cx| {
 10046	                        runtime.error = Some(error.to_string());
 10047	                        cx.notify();
 10048	                    });
 10049	                }
 10050	            }
 10051	        })
 10052	        .detach();
 10053	    }
 10054	
 10055	    fn ensure_command_catalog(&mut self, cx: &mut Context<Self>) {
 10056	        let (client, session_id) = {
 10057	            let runtime = self.runtime.read(cx);
 10058	            match (&runtime.session_client, &runtime.active_session_id) {
 10059	                (Some(client), Some(session_id)) => (client.clone(), session_id.clone()),
 10060	                _ => return,
 10061	            }
 10062	        };
 10063	        let key = session_id.as_str().to_owned();
 10064	        if self.command_catalog.contains_key(&key) || self.command_catalog_loading.contains(&key) {
 10065	            return;
 10066	        }
 10067	        self.command_catalog_loading.insert(key.clone());
 10068	        cx.spawn(async move |this, cx| {
 10069	            let result = client
 10070	                .unary_args::<Vec<NativeCommandDescriptor>>(
 10071	                    "commands/list",
 10072	                    json!({ "agentId": session_id }),
 10073	                )
 10074	                .await;
 10075	            let _ = this.update(cx, |this, cx| {
 10076	                this.command_catalog_loading.remove(&key);
 10077	                match result {
 10078	                    Ok(commands) => {
 10079	                        this.command_catalog.insert(key, commands);
 10080	                    }
 10081	                    Err(error) => {
 10082	                        this.command_catalog.insert(key, Vec::new());
 10083	                        this.runtime.update(cx, |runtime, cx| {
 10084	                            runtime.error = Some(error.to_string());
 10085	                            cx.notify();
 10086	                        });
 10087	                    }
 10088	                }
 10089	                cx.notify();
 10090	            });
 10091	        })
 10092	        .detach();
 10093	    }
 10094	
 10095	    fn ensure_skill_catalog(&mut self, cx: &mut Context<Self>) {
 10096	        let (client, session_id) = {
 10097	            let runtime = self.runtime.read(cx);
 10098	            match (&runtime.session_client, &runtime.active_session_id) {
 10099	                (Some(client), Some(session_id)) => (client.clone(), session_id.clone()),
 10100	                _ => return,
 10101	            }
 10102	        };
 10103	        let key = session_id.as_str().to_owned();
 10104	        if self.skill_catalog.contains_key(&key) || self.skill_catalog_loading.contains(&key) {
 10105	            return;
 10106	        }
 10107	        self.skill_catalog_loading.insert(key.clone());
 10108	        cx.spawn(async move |this, cx| {
 10109	            let result = client
 10110	                .unary_args::<NativeSkillCatalog>("skills/list", json!({ "sessionId": session_id }))
 10111	                .await;
 10112	            let _ = this.update(cx, |this, cx| {
 10113	                this.skill_catalog_loading.remove(&key);
 10114	                this.skill_catalog.insert(
 10115	                    key,
 10116	                    result.map(|catalog| catalog.skills).unwrap_or_default(),
 10117	                );
 10118	                cx.notify();
 10119	            });
 10120	        })
 10121	        .detach();
 10122	    }
 10123	
 10124	    fn replace_composer_span(
 10125	        &mut self,
 10126	        start: usize,
 10127	        end: usize,
 10128	        replacement: &str,
 10129	        cx: &mut Context<Self>,
 10130	    ) {
 10131	        let mut draft = self.composer_draft_text(cx);
 10132	        if start > end
 10133	            || end > draft.len()
 10134	            || !draft.is_char_boundary(start)
 10135	            || !draft.is_char_boundary(end)
 10136	        {
 10137	            return;
 10138	        }
 10139	        draft.replace_range(start..end, replacement);
 10140	        let caret = start + replacement.len();
 10141	        self.composer.update(cx, |bar, cx| {
 10142	            bar.editor().update(cx, |input, cx| {
 10143	                let mut next = Draft::new(&draft);
 10144	                next.select_to(caret, false);
 10145	                input.set_draft(next, cx);
 10146	            });
 10147	        });
 10148	    }
 10149	
 10150	    fn execute_command_line(&mut self, line: String, clear_draft: bool, cx: &mut Context<Self>) {
 10151	        let Some(session) = self.runtime.read(cx).session.clone() else {
 10152	            return;
 10153	        };
 10154	        if clear_draft {
 10155	            self.composer.update(cx, |bar, cx| {
 10156	                bar.editor().update(cx, |input, cx| {
 10157	                    input.set_draft(Draft::new(""), cx);
 10158	                });
 10159	            });
 10160	        }
 10161	        let runtime_entity = self.runtime.clone();
 10162	        cx.spawn(async move |_, cx| {
 10163	            if let Err(error) = session.command(line).await {
 10164	                let _ = runtime_entity.update(cx, |runtime, cx| {
 10165	                    runtime.error = Some(error.to_string());
 10166	                    cx.notify();
 10167	                });
 10168	            }
 10169	        })
 10170	        .detach();
 10171	    }
 10172	
 10173	    fn handle_command_menu_key(&mut self, key: &str, cx: &mut Context<Self>) {
 10174	        let reference_menu = self.reference_menu.borrow().clone();
 10175	        if let Some(menu) = reference_menu {
 10176	            match key {
 10177	                "escape" => {
 10178	                    self.reference_menu_dismissed =
 10179	                        Some((menu.hit.span.start, menu.hit.query.clone()));
 10180	                    self.reference_menu.replace(None);
 10181	                    self.reference_menu_highlight = 0;
 10182	                    cx.notify();
 10183	                }
 10184	                _ if menu.rows.is_empty() => {}
 10185	                "up" | "down" | "home" | "end" => {
 10186	                    let len = menu.rows.len();
 10187	                    let current = self.reference_menu_highlight.min(len - 1);
 10188	                    self.reference_menu_highlight = match key {
 10189	                        "home" => 0,
 10190	                        "end" => len - 1,
 10191	                        "up" => (current + len - 1) % len,
 10192	                        _ => (current + 1) % len,
 10193	                    };
 10194	                    cx.notify();
 10195	                }
 10196	                "enter" | "tab" => {
 10197	                    let index = self.reference_menu_highlight.min(menu.rows.len() - 1);
 10198	                    let row = menu.rows[index].clone();
 10199	                    self.pick_reference_candidate(
 10200	                        row.clone(),
 10201	                        menu.hit.clone(),
 10202	                        key == "tab" && row.drill,
 10203	                        cx,
 10204	                    );
 10205	                }
 10206	                _ => {}
 10207	            }
 10208	            return;
 10209	        }
 10210	        let candidates = self.command_menu_candidates.borrow().clone();
 10211	        if candidates.is_empty() {
 10212	            return;
 10213	        }
 10214	        match key {
 10215	            "up" | "down" | "home" | "end" => {
 10216	                let len = candidates.len();
 10217	                let current = self.command_menu_highlight.min(len - 1);
 10218	                self.command_menu_highlight = match key {
 10219	                    "home" => 0,
 10220	                    "end" => len - 1,
 10221	                    "up" => (current + len - 1) % len,
 10222	                    _ => (current + 1) % len,
 10223	                };
 10224	                cx.notify();
 10225	            }
 10226	            "enter" | "tab" => {
 10227	                let index = self.command_menu_highlight.min(candidates.len() - 1);
 10228	                let (command, hit) = candidates[index].clone();
 10229	                self.pick_command_candidate(command, hit, cx);
 10230	                self.command_menu_highlight = 0;
 10231	            }
 10232	            "escape" => {
 10233	                let index = self.command_menu_highlight.min(candidates.len() - 1);
 10234	                let hit = candidates[index].1.clone();
 10235	                self.command_menu_dismissed = Some((hit.span.start, hit.query));
 10236	                self.command_menu_highlight = 0;
 10237	                cx.notify();
 10238	            }
 10239	            _ => {}
 10240	        }
 10241	    }
 10242	
 10243	    fn pick_command_candidate(
 10244	        &mut self,
 10245	        command: NativeCommandDescriptor,
 10246	        hit: dsh_client_ui_input_trigger::units::u141b::TriggerHit,
 10247	        cx: &mut Context<Self>,
 10248	    ) {
 10249	        if command.input.is_some() {
 10250	            let shown = if matches!(
 10251	                command.name.as_str(),
 10252	                "goal" | "plan" | "feedback" | "compact" | "permission" | "export"
 10253	            ) {
 10254	                cx.t("command", &format!("token.{}", command.name))
 10255	                    .to_string()
 10256	            } else {
 10257	                command.name.clone()
 10258	            };
 10259	            self.replace_composer_span(hit.span.start, hit.span.end, &format!("/{shown} "), cx);
 10260	        } else {
 10261	            self.replace_composer_span(hit.span.start, hit.span.end, "", cx);
 10262	            self.execute_command_line(format!("/{}", command.name), false, cx);
 10263	        }
 10264	    }
 10265	
 10266	    fn ensure_reference_menu(
 10267	        &mut self,
 10268	        hit: &dsh_client_ui_input_trigger::units::u141b::TriggerHit,
 10269	        cx: &mut Context<Self>,
 10270	    ) {
 10271	        if hit.trigger != dsh_client_ui_input_trigger::units::u141b::TriggerChar::At {
 10272	            if self.reference_menu.borrow().is_some() {
 10273	                self.reference_menu.replace(None);
 10274	                self.reference_menu_highlight = 0;
 10275	            }
 10276	            return;
 10277	        }
 10278	        if self
 10279	            .reference_menu_dismissed
 10280	            .as_ref()
 10281	            .is_some_and(|(start, query)| *start == hit.span.start && hit.query.starts_with(query))
 10282	        {
 10283	            self.reference_menu.replace(None);
 10284	            return;
 10285	        }
 10286	        if self
 10287	            .reference_menu
 10288	            .borrow()
 10289	            .as_ref()
 10290	            .is_some_and(|menu| menu.hit == *hit)
 10291	        {
 10292	            return;
 10293	        }
 10294	        let (client, session_id) = {
 10295	            let runtime = self.runtime.read(cx);
 10296	            match (&runtime.session_client, &runtime.active_session_id) {
 10297	                (Some(client), Some(session_id)) => (client.clone(), session_id.clone()),
 10298	                _ => {
 10299	                    self.reference_menu.replace(None);
 10300	                    return;
 10301	                }
 10302	            }
 10303	        };
 10304	        self.reference_menu_generation += 1;
 10305	        let generation = self.reference_menu_generation;
 10306	        self.reference_menu_highlight = 0;
 10307	        let drilled = self
 10308	            .reference_menu_drilled
 10309	            .as_ref()
 10310	            .is_some_and(|(start, mention)| {
 10311	                *start == hit.span.start
 10312	                    && mention
 10313	                        .strip_prefix("@\"")
 10314	                        .or_else(|| mention.strip_prefix('@'))
 10315	                        .unwrap_or(mention)
 10316	                        == hit.query
 10317	            });
 10318	        self.reference_menu.replace(Some(NativeReferenceMenu {
 10319	            hit: hit.clone(),
 10320	            generation,
 10321	            loading: true,
 10322	            drilled,
 10323	            rows: Vec::new(),
 10324	        }));
 10325	        let locale = cx.global::<Catalog>().locale();
 10326	        let session_key = session_id.as_str().to_owned();
 10327	        let summaries = self
 10328	            .runtime
 10329	            .read(cx)
 10330	            .sessions
 10331	            .as_ref()
 10332	            .map(|sessions| sessions.list_snapshot().by_id)
 10333	            .unwrap_or_default()
 10334	            .into_iter()
 10335	            .map(|(id, row)| {
 10336	                (
 10337	                    id.as_str().to_owned(),
 10338	                    (
 10339	                        row.parent_id.map(|parent| parent.as_str().to_owned()),
 10340	                        row.origin,
 10341	                        row.updated_at,
 10342	                    ),
 10343	                )
 10344	            })
 10345	            .collect::<HashMap<_, _>>();
 10346	        let reference_menu = self.reference_menu.clone();
 10347	        let hit = hit.clone();
 10348	        cx.spawn(async move |this, cx| {
 10349	            let query = hit.query.clone();
 10350	            let files = client
 10351	                .unary_args::<Vec<NativeFileReferenceCandidate>>(
 10352	                    "fileReferences/list",
 10353	                    json!({ "agentId": session_id.clone(), "query": query.clone() }),
 10354	                )
 10355	                .await;
 10356	            let sessions = if hit.quoted {
 10357	                Ok(Vec::new())
 10358	            } else {
 10359	                client
 10360	                    .unary_args::<Vec<NativeSessionReferenceCandidate>>(
 10361	                        "sessionReferenceResolver/candidates",
 10362	                        json!({ "agentId": session_id, "query": query }),
 10363	                    )
 10364	                    .await
 10365	            };
 10366	            let _ = this.update(cx, move |_this, cx| {
 10367	                let current = reference_menu.borrow().as_ref().map(|menu| menu.generation);
 10368	                if current != Some(generation) {
 10369	                    return;
 10370	                }
 10371	                let translator = ReferenceTranslator::new(locale);
 10372	                let with_location =
 10373	                    crumbs_for(&hit.query, hit.quoted, drilled, &translator).is_none();
 10374	                let mut rows = Vec::new();
 10375	                if let Ok(files) = files {
 10376	                    for file in files {
 10377	                        rows.extend(file_candidate(
 10378	                            &FileCandidateInput {
 10379	                                path: &file.path,
 10380	                                kind: file.kind,
 10381	                            },
 10382	                            hit.quoted,
 10383	                            with_location,
 10384	                            &translator,
 10385	                        ));
 10386	                    }
 10387	                }
 10388	                if let Ok(candidates) = sessions {
 10389	                    let now = chrono::Utc::now().timestamp_millis();
 10390	                    let home = std::env::var("HOME").ok();
 10391	                    let mut children = Vec::new();
 10392	                    let mut ordinary = Vec::new();
 10393	                    for candidate in candidates {
 10394	                        let summary = summaries.get(&candidate.session_id);
 10395	                        let child = summary.is_some_and(|(_, origin, _)| {
 10396	                            *origin == Some(api::SessionOrigin::Subagent)
 10397	                        }) && summary.is_some_and(|(parent, _, _)| {
 10398	                            parent.as_deref() == Some(session_key.as_str())
 10399	                        });
 10400	                        let updated_at = summary
 10401	                            .map(|(_, _, updated_at)| *updated_at)
 10402	                            .unwrap_or(candidate.created_at);
 10403	                        let section = if child {
 10404	                            translator.t(
 10405	                                dsh_client_ui_reference::units::u147c::CopyKey::SectionSubagents,
 10406	                            )
 10407	                        } else {
 10408	                            translator
 10409	                                .t(dsh_client_ui_reference::units::u147c::CopyKey::SectionSessions)
 10410	                        };
 10411	                        let row = session_candidate(
 10412	                            &SessionCandidateInput {
 10413	                                mention: &candidate.mention,
 10414	                                cwd: candidate.cwd.as_deref(),
 10415	                                same_workspace: candidate.same_workspace,
 10416	                            },
 10417	                            candidate
 10418	                                .display_title
 10419	                                .as_deref()
 10420	                                .unwrap_or(candidate.label.as_str()),
 10421	                            updated_at,
 10422	                            now,
 10423	                            home.as_deref(),
 10424	                            &section,
 10425	                            &translator,
 10426	                        );
 10427	                        if child {
 10428	                            children.push(row);
 10429	                        } else {
 10430	                            ordinary.push(row);
 10431	                        }
 10432	                    }
 10433	                    rows.extend(children);
 10434	                    rows.extend(ordinary);
 10435	                }
 10436	                rows.truncate(32);
 10437	                if rows.is_empty() {
 10438	                    reference_menu.replace(None);
 10439	                } else if let Some(menu) = reference_menu.borrow_mut().as_mut() {
 10440	                    menu.loading = false;
 10441	                    menu.rows = rows;
 10442	                }
 10443	                cx.notify();
 10444	            });
 10445	        })
 10446	        .detach();
 10447	    }
 10448	
 10449	    fn pick_reference_candidate(
 10450	        &mut self,
 10451	        row: ReferenceCandidateRow,
 10452	        hit: dsh_client_ui_input_trigger::units::u141b::TriggerHit,
 10453	        drill: bool,
 10454	        cx: &mut Context<Self>,
 10455	    ) {
 10456	        let parsed = parse_candidate(Some(&row.value)).and_then(Result::ok);
 10457	        let Some(value) = parsed else { return };
 10458	        let replacement = match value {
 10459	            dsh_client_ui_reference::units::u147c::ReferenceCandidateValue::File {
 10460	                file_kind,
 10461	                mention,
 10462	                ..
 10463	            } if file_kind == ReferenceCandidateKind::Directory && drill => mention,
 10464	            dsh_client_ui_reference::units::u147c::ReferenceCandidateValue::File {
 10465	                mention,
 10466	                ..
 10467	            } => {
 10468	                let cwd = self
 10469	                    .runtime
 10470	                    .read(cx)
 10471	                    .active_session_id
 10472	                    .as_ref()
 10473	                    .and_then(|session_id| {
 10474	                        self.runtime
 10475	                            .read(cx)
 10476	                            .sessions
 10477	                            .as_ref()?
 10478	                            .list_snapshot()
 10479	                            .by_id
 10480	                            .get(session_id)
 10481	                            .and_then(|row| row.cwd.clone())
 10482	                    });
 10483	                let mention = absolute_mention(&mention, cwd.as_deref());
 10484	                let tail = self
 10485	                    .composer_draft_text(cx)
 10486	                    .get(hit.span.end..)
 10487	                    .and_then(|tail| tail.chars().next());
 10488	                if tail == Some(' ') {
 10489	                    mention
 10490	                } else {
 10491	                    format!("{mention} ")
 10492	                }
 10493	            }
 10494	            dsh_client_ui_reference::units::u147c::ReferenceCandidateValue::Session {
 10495	                mention,
 10496	                ..
 10497	            } => {
 10498	                let tail = self
 10499	                    .composer_draft_text(cx)
 10500	                    .get(hit.span.end..)
 10501	                    .and_then(|tail| tail.chars().next());
 10502	                if tail == Some(' ') {
 10503	                    mention
 10504	                } else {
 10505	                    format!("{mention} ")
 10506	                }
 10507	            }
 10508	        };
 10509	        self.replace_composer_span(hit.span.start, hit.span.end, &replacement, cx);
 10510	        if drill {
 10511	            self.reference_menu_drilled = Some((hit.span.start, replacement));
 10512	            self.reference_menu_highlight = 0;
 10513	        } else {
 10514	            self.reference_menu_drilled = None;
 10515	            self.reference_menu.replace(None);
 10516	            self.reference_menu_highlight = 0;
 10517	        }
 10518	        cx.notify();
 10519	    }
 10520	
 10521	    fn reference_menu_overlay(
 10522	        &self,
 10523	        menu: NativeReferenceMenu,
 10524	        shell: Entity<Self>,
 10525	        cx: &mut Context<Self>,
 10526	    ) -> AnyElement {
 10527	        let p = cx.theme().palette;
 10528	        let locale = cx.global::<Catalog>().locale();
 10529	        let mut list = div()
 10530	            .flex()
 10531	            .flex_col()
 10532	            .min_h_0()
 10533	            .overflow_hidden()
 10534	            .max_h(px(400.0));
 10535	        if menu.loading && menu.rows.is_empty() {
 10536	            for width in [0.32_f32, 0.48] {
 10537	                list = list.child(
 10538	                    div().min_h(px(34.0)).px(px(8.0)).py(px(6.0)).child(
 10539	                        div()
 10540	                            .h(px(18.0))
 10541	                            .w(relative(width))
 10542	                            .rounded(px(radius::XS))
 10543	                            .bg(p.alias_bg_skeleton),
 10544	                    ),
 10545	                );
 10546	            }
 10547	        }
 10548	        let active_index = self.reference_menu_highlight;
 10549	        let mut last_section: Option<String> = None;
 10550	        for (row_index, row) in menu.rows.iter().cloned().enumerate() {
 10551	            if Some(&row.section) != last_section.as_ref() {
 10552	                let first = last_section.is_none();
 10553	                last_section = Some(row.section.clone());
 10554	                list = list.child(
 10555	                    div()
 10556	                        .flex_none()
 10557	                        .min_h(px(23.0))
 10558	                        .px(px(8.0))
 10559	                        .pt(px(5.0))
 10560	                        .pb(px(2.0))
 10561	                        .when(!first, |heading| heading.mt(px(3.0)))
 10562	                        .text_size(px(11.0))
 10563	                        .line_height(px(16.0))
 10564	                        .font_weight(FontWeight::MEDIUM)
 10565	                        .text_color(p.alias_label_tertiary)
 10566	                        .child(row.section.clone()),
 10567	                );
 10568	            }
 10569	            let row_shell = shell.clone();
 10570	            let row_hit = menu.hit.clone();
 10571	            let pick_row = row.clone();
 10572	            let drill_shell = shell.clone();
 10573	            let drill_hit = menu.hit.clone();
 10574	            let drill_row = row.clone();
 10575	            let glyph = match row.icon {
 10576	                ReferenceRowIcon::File => "browse-outline",
 10577	                ReferenceRowIcon::Folder => "folder-close",
 10578	                ReferenceRowIcon::Session => "session-outline",
 10579	            };
 10580	            list = list.child(
 10581	                div()
 10582	                    .id(SharedString::from(format!("reference-row-{row_index}")))
 10583	                    .flex()
 10584	                    .items_center()
 10585	                    .gap(px(6.0))
 10586	                    .w_full()
 10587	                    .min_h(px(34.0))
 10588	                    .px(px(8.0))
 10589	                    .py(px(6.0))
 10590	                    .rounded(px(radius::MD))
 10591	                    .cursor_pointer()
 10592	                    .text_size(px(13.0))
 10593	                    .line_height(px(20.0))
 10594	                    .text_color(p.alias_label_primary)
 10595	                    .when(row_index == active_index, |element| {
 10596	                        element.bg(p.alias_interactive_bg_hover)
 10597	                    })
 10598	                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 10599	                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
 10600	                        cx.stop_propagation();
 10601	                        let _ = row_shell.update(cx, |this, cx| {
 10602	                            this.pick_reference_candidate(
 10603	                                pick_row.clone(),
 10604	                                row_hit.clone(),
 10605	                                false,
 10606	                                cx,
 10607	                            );
 10608	                        });
 10609	                    })
 10610	                    .child(
 10611	                        div()
 10612	                            .flex_none()
 10613	                            .size(px(14.0))
 10614	                            .text_color(p.alias_menu_icon)
 10615	                            .child(icon(glyph).size(14.0)),
 10616	                    )
 10617	                    .child(
 10618	                        div()
 10619	                            .flex_none()
 10620	                            .max_w(relative(0.4))
 10621	                            .truncate()
 10622	                            .whitespace_nowrap()
 10623	                            .child(row.name.clone()),
 10624	                    )
 10625	                    .when_some(row.description.clone(), |element, description| {
 10626	                        element.child(
 10627	                            div()
 10628	                                .flex_1()
 10629	                                .min_w_0()
 10630	                                .truncate()
 10631	                                .text_right()
 10632	                                .text_size(px(12.0))
 10633	                                .line_height(px(18.0))
 10634	                                .text_color(p.alias_label_tertiary)
 10635	                                .child(description),
 10636	                        )
 10637	                    })
 10638	                    .when(row.drill, |element| {
 10639	                        element.child(
 10640	                            div()
 10641	                                .id(SharedString::from(format!("reference-drill-{row_index}")))
 10642	                                .flex_none()
 10643	                                .size(px(18.0))
 10644	                                .rounded(px(radius::XS))
 10645	                                .items_center()
 10646	                                .justify_center()
 10647	                                .text_color(p.alias_menu_icon)
 10648	                                .hover(move |style| {
 10649	                                    style
 10650	                                        .bg(p.alias_interactive_bg_hover)
 10651	                                        .text_color(p.alias_label_primary)
 10652	                                })
 10653	                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
 10654	                                    cx.stop_propagation();
 10655	                                    let _ = drill_shell.update(cx, |this, cx| {
 10656	                                        this.pick_reference_candidate(
 10657	                                            drill_row.clone(),
 10658	                                            drill_hit.clone(),
 10659	                                            true,
 10660	                                            cx,
 10661	                                        );
 10662	                                    });
 10663	                                })
 10664	                                .child(icon("chevron-right-outline").size(12.0)),
 10665	                        )
 10666	                    }),
 10667	            );
 10668	        }
 10669	        let translator = ReferenceTranslator::new(locale);
 10670	        let breadcrumbs = crumbs_for(&menu.hit.query, menu.hit.quoted, menu.drilled, &translator)
 10671	            .map(|trail| {
 10672	                let mut children: Vec<AnyElement> = Vec::new();
 10673	                for (index, crumb) in trail.into_iter().enumerate() {
 10674	                    if index > 0 {
 10675	                        children.push(
 10676	                            div()
 10677	                                .flex_none()
 10678	                                .text_color(p.alias_menu_icon)
 10679	                                .child(icon("chevron-right-outline").size(10.0))
 10680	                                .into_any_element(),
 10681	                        );
 10682	                    }
 10683	                    let current = crumb.current;
 10684	                    let crumb_shell = shell.clone();
 10685	                    let crumb_hit = menu.hit.clone();
 10686	                    let row = ReferenceCandidateRow {
 10687	                        name: crumb.label.clone(),
 10688	                        description: None,
 10689	                        icon: ReferenceRowIcon::Folder,
 10690	                        section: String::new(),
 10691	                        value: crumb.value,
 10692	                        drill: true,
 10693	                    };
 10694	                    children.push(
 10695	                        div()
 10696	                            .id(SharedString::from(format!("reference-crumb-{index}")))
 10697	                            .flex_none()
 10698	                            .max_w(relative(0.4))
 10699	                            .truncate()
 10700	                            .whitespace_nowrap()
 10701	                            .px(px(5.0))
 10702	                            .py(px(2.0))
 10703	                            .rounded(px(radius::SM))
 10704	                            .text_size(px(11.0))
 10705	                            .line_height(px(16.0))
 10706	                            .text_color(if current {
 10707	                                p.alias_label_primary
 10708	                            } else {
 10709	                                p.alias_label_tertiary
 10710	                            })
 10711	                            .when(!current, |element| {
 10712	                                element.cursor_pointer().hover(move |style| {
 10713	                                    style
 10714	                                        .bg(p.alias_interactive_bg_hover)
 10715	                                        .text_color(p.alias_label_primary)
 10716	                                })
 10717	                            })
 10718	                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
 10719	                                cx.stop_propagation();
 10720	                                if current {
 10721	                                    return;
 10722	                                }
 10723	                                let _ = crumb_shell.update(cx, |this, cx| {
 10724	                                    this.pick_reference_candidate(
 10725	                                        row.clone(),
 10726	                                        crumb_hit.clone(),
 10727	                                        true,
 10728	                                        cx,
 10729	                                    );
 10730	                                });
 10731	                            })
 10732	                            .child(crumb.label)
 10733	                            .into_any_element(),
 10734	                    );
 10735	                }
 10736	                div()
 10737	                    .flex_none()
 10738	                    .flex()
 10739	                    .items_center()
 10740	                    .flex_wrap()
 10741	                    .gap(px(2.0))
 10742	                    .px(px(3.0))
 10743	                    .pt(px(3.0))
 10744	                    .pb(px(5.0))
 10745	                    .mb(px(2.0))
 10746	                    .border_b(px(0.5))
 10747	                    .border_color(p.alias_border_l1)
 10748	                    .children(children)
 10749	                    .into_any_element()
 10750	            });
 10751	        div()
 10752	            .absolute()
 10753	            .bottom_full()
 10754	            .left_0()
 10755	            .right_0()
 10756	            .mb(px(4.0))
 10757	            .p(px(4.0))
 10758	            .rounded(px(radius::LG))
 10759	            .bg(p.specific_menu)
 10760	            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
 10761	            .when_some(breadcrumbs, |menu, breadcrumbs| menu.child(breadcrumbs))
 10762	            .child(list)
 10763	            .into_any_element()
 10764	    }
 10765	
 10766	    fn command_menu_overlay(
 10767	        &self,
 10768	        hit: dsh_client_ui_input_trigger::units::u141b::TriggerHit,
 10769	        commands: Vec<NativeCommandDescriptor>,
 10770	        loading: bool,
 10771	        shell: Entity<Self>,
 10772	        cx: &mut Context<Self>,
 10773	    ) -> AnyElement {
 10774	        let p = cx.theme().palette;
 10775	        let mut rows: Vec<(NativeCommandDescriptor, String, String, Option<String>)> = commands
 10776	            .into_iter()
 10777	            .filter(|command| {
 10778	                hit.position == dsh_client_ui_input_trigger::units::u141b::TriggerPosition::Leading
 10779	                    || command.input.is_none()
 10780	            })
 10781	            .map(|command| {
 10782	                let localized = matches!(
 10783	                    command.name.as_str(),
 10784	                    "goal" | "plan" | "feedback" | "compact" | "permission" | "export"
 10785	                );
 10786	                let label = if localized {
 10787	                    cx.t("command", &format!("label.{}", command.name))
 10788	                        .to_string()
 10789	                } else {
 10790	                    command.name.clone()
 10791	                };
 10792	                let description = if localized {
 10793	                    cx.t("command", &format!("description.{}", command.name))
 10794	                        .to_string()
 10795	                } else {
 10796	                    command.description.clone()
 10797	                };
 10798	                let section = if hit.query.is_empty() {
 10799	                    Some(
 10800	                        if matches!(command.name.as_str(), "goal" | "plan" | "feedback" | "file") {
 10801	                            cx.t("command", "section.add").to_string()
 10802	                        } else {
 10803	                            cx.t("command", "section.commands").to_string()
 10804	                        },
 10805	                    )
 10806	                } else {
 10807	                    None
 10808	                };
 10809	                (command, label, description, section)
 10810	            })
 10811	            .collect();
 10812	        if !hit.query.is_empty() {
 10813	            let index = dsh_util_text_search::units::u078a::TextSearchIndex::new(
 10814	                rows,
 10815	                |(command, label, _, _)| dsh_util_text_search::units::u078a::SearchKeys {
 10816	                    fuzzy: vec![Some(command.name.clone()), Some(label.clone())],
 10817	                    substring: Vec::new(),
 10818	                },
 10819	            );
 10820	            rows = index.search(&hit.query).into_iter().cloned().collect();
 10821	        }
 10822	        rows.sort_by_key(|(command, _, _, _)| {
 10823	            if hit.query.is_empty() {
 10824	                match command.name.as_str() {
 10825	                    "file" => 0,
 10826	                    "goal" => 1,
 10827	                    "plan" => 2,
 10828	                    "feedback" => 3,
 10829	                    "compact" => 10,
 10830	                    "permission" => 11,
 10831	                    "model" => 12,
 10832	                    "export" => 13,
 10833	                    _ => 20,
 10834	                }
 10835	            } else {
 10836	                0
 10837	            }
 10838	        });
 10839	        *self.command_menu_candidates.borrow_mut() = rows
 10840	            .iter()
 10841	            .map(|(command, _, _, _)| (command.clone(), hit.clone()))
 10842	            .collect();
 10843	        if self.command_menu_highlight >= rows.len() {
 10844	            // Rendering is immutable here; the next key/render normalizes this
 10845	            // value. Keeping the stored index monotonic mirrors the oracle's
 10846	            // clamped active row without mutating during layout.
 10847	        }
 10848	        let mut list = div()
 10849	            .flex()
 10850	            .flex_col()
 10851	            .min_h_0()
 10852	            .overflow_hidden()
 10853	            .max_h(px(400.0));
 10854	        let mut last_section: Option<String> = None;
 10855	        if loading && rows.is_empty() {
 10856	            for width in [0.32_f32, 0.48] {
 10857	                list = list.child(
 10858	                    div().min_h(px(34.0)).px(px(8.0)).py(px(6.0)).child(
 10859	                        div()
 10860	                            .h(px(18.0))
 10861	                            .w(relative(width))
 10862	                            .rounded(px(radius::XS))
 10863	                            .bg(p.alias_bg_skeleton),
 10864	                    ),
 10865	                );
 10866	            }
 10867	        }
 10868	        let active_index = self.command_menu_highlight;
 10869	        for (row_index, (command, label, description, section)) in rows.into_iter().enumerate() {
 10870	            if section.is_some() && section != last_section {
 10871	                let first = last_section.is_none();
 10872	                last_section = section.clone();
 10873	                list = list.child(
 10874	                    div()
 10875	                        .flex_none()
 10876	                        .min_h(px(23.0))
 10877	                        .px(px(8.0))
 10878	                        .pt(px(5.0))
 10879	                        .pb(px(2.0))
 10880	                        .when(!first, |row| row.mt(px(3.0)))
 10881	                        .text_size(px(11.0))
 10882	                        .line_height(px(16.0))
 10883	                        .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM)
 10884	                        .text_color(p.alias_label_tertiary)
 10885	                        .child(section.unwrap_or_default()),
 10886	                );
 10887	            }
 10888	            let row_command = command.clone();
 10889	            let row_hit = hit.clone();
 10890	            let row_shell = shell.clone();
 10891	            let name = command.name.clone();
 10892	            let alias = (!label.eq_ignore_ascii_case(&name)).then_some(name);
 10893	            let glyph = match command.name.as_str() {
 10894	                "goal" => Some("goal-outline"),
 10895	                "plan" => Some("plan-outline"),
 10896	                "feedback" => Some("paper-plane-outline"),
 10897	                "compact" => Some("compact-outline"),
 10898	                "permission" => Some("shield-outline"),
 10899	                "export" => Some("download-outline"),
 10900	                _ => None,
 10901	            };
 10902	            list = list.child(
 10903	                div()
 10904	                    .id(SharedString::from(format!(
 10905	                        "slash-command-{}",
 10906	                        command.name
 10907	                    )))
 10908	                    .flex()
 10909	                    .items_center()
 10910	                    .gap(px(6.0))
 10911	                    .w_full()
 10912	                    .min_h(px(34.0))
 10913	                    .px(px(8.0))
 10914	                    .py(px(6.0))
 10915	                    .rounded(px(radius::MD))
 10916	                    .cursor_pointer()
 10917	                    .text_size(px(13.0))
 10918	                    .line_height(px(20.0))
 10919	                    .text_color(p.alias_label_primary)
 10920	                    .when(row_index == active_index, |row| {
 10921	                        row.bg(p.alias_interactive_bg_hover)
 10922	                    })
 10923	                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 10924	                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
 10925	                        cx.stop_propagation();
 10926	                        let _ = row_shell.update(cx, |this, cx| {
 10927	                            this.pick_command_candidate(row_command.clone(), row_hit.clone(), cx);
 10928	                        });
 10929	                    })
 10930	                    .when_some(glyph, |row, glyph| {
 10931	                        row.child(
 10932	                            div()
 10933	                                .flex_none()
 10934	                                .size(px(14.0))
 10935	                                .text_color(p.alias_menu_icon)
 10936	                                .child(icon(glyph).size(14.0)),
 10937	                        )
 10938	                    })
 10939	                    .child(
 10940	                        div()
 10941	                            .flex_none()
 10942	                            .max_w(relative(0.4))
 10943	                            .truncate()
 10944	                            .whitespace_nowrap()
 10945	                            .child(label),
 10946	                    )
 10947	                    .when_some(alias, |row, alias| {
 10948	                        row.child(
 10949	                            div()
 10950	                                .flex_none()
 10951	                                .max_w(relative(0.2))
 10952	                                .truncate()
 10953	                                .text_size(px(12.0))
 10954	                                .line_height(px(18.0))
 10955	                                .text_color(p.alias_label_tertiary)
 10956	                                .child(alias),
 10957	                        )
 10958	                    })
 10959	                    .child(
 10960	                        div()
 10961	                            .flex_1()
 10962	                            .min_w_0()
 10963	                            .truncate()
 10964	                            .text_right()
 10965	                            .text_size(px(12.0))
 10966	                            .line_height(px(18.0))
 10967	                            .text_color(p.alias_label_tertiary)
 10968	                            .child(description),
 10969	                    ),
 10970	            );
 10971	        }
 10972	        div()
 10973	            .absolute()
 10974	            .bottom_full()
 10975	            .left_0()
 10976	            .right_0()
 10977	            .mb(px(4.0))
 10978	            .p(px(4.0))
 10979	            .rounded(px(radius::LG))
 10980	            .bg(p.specific_menu)
 10981	            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
 10982	            .child(list)
 10983	            .into_any_element()
 10984	    }
 10985	
 10986	    fn composer_draft_text(&self, cx: &App) -> String {
 10987	        self.composer
 10988	            .read(cx)
 10989	            .editor()
 10990	            .read(cx)
 10991	            .draft()
 10992	            .text()
 10993	            .to_owned()
 10994	    }
 10995	
 10996	    fn steer_composer_queue(&mut self, cx: &mut Context<Self>) {
 10997	        let (running, subagent, session, queued) = match self.runtime.read(cx).session.as_ref() {
 10998	            Some(session) => {
 10999	                let snapshot = session.snapshot();
 11000	                let queued = session
 11001	                    .projections
 11002	                    .get("inbox")
 11003	                    .map(|inbox| decode_inbox_projection(&inbox).next_turn)
 11004	                    .unwrap_or_default();
 11005	                (
 11006	                    snapshot.running,
 11007	                    snapshot.subagent,
 11008	                    Some(session.clone()),
 11009	                    queued,
 11010	                )
 11011	            }
 11012	            None => (false, None, None, Vec::new()),
 11013	        };
 11014	        let steering_available = composer_steering_available(subagent.as_ref());
 11015	        if !running || !steering_available || queued.is_empty() {
 11016	            return;
 11017	        }
 11018	        let Some(session) = session else { return };
 11019	        let runtime_entity = self.runtime.clone();
 11020	        let steer_failed_text = cx.t(ns::CONVERSATION, "queue.steerFailed").to_string();
 11021	        cx.spawn(async move |_, cx| {
 11022	            for item in queued {
 11023	                match session
 11024	                    .update_queue(api::MessageId::from(item.id), api::QueueAction::Steer)
 11025	                    .await
 11026	                {
 11027	                    Ok(_) => continue,
 11028	                    Err(error)
 11029	                        if error.code == "session/steer-unavailable"
 11030	                            || error.code == "session/queue-item-not-found" =>
 11031	                    {
 11032	                        return;
 11033	                    }
 11034	                    Err(_) => {
 11035	                        let _ = runtime_entity.update(cx, |runtime, cx| {
 11036	                            runtime.error = Some(steer_failed_text.clone());
 11037	                            cx.notify();
 11038	                        });
 11039	                        return;
 11040	                    }
 11041	                }
 11042	            }
 11043	        })
 11044	        .detach();
 11045	    }
 11046	
 11047	    fn submit_composer(&mut self, accelerated: bool, cx: &mut Context<Self>) {
 11048	        let draft_text = self.composer_draft_text(cx);
 11049	        let (running, subagent) = match self.runtime.read(cx).session.as_ref() {
 11050	            Some(session) => {
 11051	                let snapshot = session.snapshot();
 11052	                (snapshot.running, snapshot.subagent)
 11053	            }
 11054	            None => (false, None),
 11055	        };
 11056	        let steering_available = composer_steering_available(subagent.as_ref());
 11057	        if accelerated && draft_text.trim().is_empty() {
 11058	            self.steer_composer_queue(cx);
 11059	            return;
 11060	        }
 11061	        let preferred = busy_enter_preference(self.setting("ui-conversation", "busyEnter"));
 11062	        let gesture = if accelerated {
 11063	            ComposerSubmitGesture::Accelerated
 11064	        } else {
 11065	            ComposerSubmitGesture::Enter
 11066	        };
 11067	        let input_mode = resolve_submit_mode(preferred, running, gesture, steering_available);
 11068	        self.submit_composer_admission(draft_text, input_mode, cx);
 11069	    }
 11070	
 11071	    fn submit_composer_admission(
 11072	        &mut self,
 11073	        draft_text: String,
 11074	        input_mode: InputSubmitMode,
 11075	        cx: &mut Context<Self>,
 11076	    ) {
 11077	        if self.composer_submitting {
 11078	            return;
 11079	        }
 11080	        let Some(body) = composer_submission_body(&draft_text) else {
 11081	            return;
 11082	        };
 11083	        let prompt_mode = composer_prompt_mode(input_mode);
 11084	        let (accept_tx, mut accept_rx) = tokio::sync::mpsc::unbounded_channel();
 11085	        let on_accept: api::session::AcceptCallback = Arc::new(move || {
 11086	            let _ = accept_tx.send(());
 11087	        });
 11088	        let submission = self.runtime.update(cx, |runtime, _| {
 11089	            runtime.begin_text_submission(body, prompt_mode, Some(on_accept))
 11090	        });
 11091	        let Some(submission) = submission else {
 11092	            cx.notify();
 11093	            return;
 11094	        };
 11095	        self.composer_submitting = true;
 11096	        self.composer_submit_gate.set(false);
 11097	        cx.notify();
 11098	        let runtime_entity = self.runtime.clone();
 11099	        let composer = self.composer.clone();
 11100	        let runtime_handle = self.runtime_handle.clone();
 11101	        cx.spawn(async move |this, cx| {
 11102	            let generation = submission.generation;
 11103	            let (done_tx, done_rx) = tokio::sync::oneshot::channel();
 11104	            runtime_handle.spawn(async move {
 11105	                let (completion_tx, completion_rx) =
 11106	                    tokio::sync::oneshot::channel::<api::RemoteResult<api::SessionPromptValue>>();
 11107	                tokio::spawn(async move {
 11108	                    let _ = completion_tx.send(submit_composer_prompt(&submission).await);
 11109	                });
 11110	                let outcome = tokio::select! {
 11111	                    completed = completion_rx => match completed {
 11112	                        Ok(result) => ComposerAdmission::Completed(result),
 11113	                        Err(_) => ComposerAdmission::TransportDropped,
 11114	                    },
 11115	                    accepted = accept_rx.recv() => match accepted {
 11116	                        Some(()) => ComposerAdmission::Accepted,
 11117	                        None => ComposerAdmission::AcceptChannelClosed,
 11118	                    },
 11119	                };
 11120	                let _ = done_tx.send(outcome);
 11121	            });
 11122	            let outcome = done_rx.await.unwrap_or(ComposerAdmission::TransportDropped);
 11123	            let mut admitted = matches!(&outcome, ComposerAdmission::Accepted);
 11124	            let mut failure = None;
 11125	            match &outcome {
 11126	                ComposerAdmission::Completed(result) => match result {
 11127	                    Ok(value) => admitted = value.accepted,
 11128	                    Err(error) => failure = Some(error.to_string()),
 11129	                },
 11130	                ComposerAdmission::AcceptChannelClosed => {
 11131	                    failure = Some("Host prompt admission closed before acceptance".to_owned());
 11132	                }
 11133	                ComposerAdmission::TransportDropped => {
 11134	                    failure = Some("Host prompt admission ended without a result".to_owned());
 11135	                }
 11136	                ComposerAdmission::Accepted => {}
 11137	            }
 11138	            if !admitted && failure.is_none() {
 11139	                failure = Some("Host prompt admission was not accepted".to_owned());
 11140	            }
 11141	            if let Some(message) = failure {
 11142	                let _ = runtime_entity.update(cx, |runtime, cx| {
 11143	                    if runtime.owns_session_generation(generation) {
 11144	                        runtime.error = Some(message);
 11145	                        cx.notify();
 11146	                    }
 11147	                });
 11148	            }
 11149	            let _ = this.update(cx, |this, cx| {
 11150	                this.composer_submitting = false;
 11151	                this.composer_submit_gate.set(true);
 11152	                if admitted && this.composer_draft_text(cx) == draft_text {
 11153	                    this.composer_placeholder_mode = ComposerPlaceholderMode::Session;
 11154	                    composer.update(cx, |bar, cx| {
 11155	                        bar.editor().update(cx, |input, cx| {
 11156	                            input.set_draft(Draft::new(""), cx);
 11157	                        });
 11158	                    });
 11159	                }
 11160	                cx.notify();
 11161	            });
 11162	        })
 11163	        .detach();
 11164	    }
 11165	
 11166	    fn stop_composer(&mut self, cx: &mut Context<Self>) {
 11167	        let Some(session) = self.runtime.read(cx).session.clone() else {
 11168	            return;
 11169	        };
 11170	        let runtime_entity = self.runtime.clone();
 11171	        cx.spawn(async move |_, cx| {
 11172	            if let Err(error) = session.cancel().await {
 11173	                let _ = runtime_entity.update(cx, |runtime, cx| {
 11174	                    runtime.error = Some(error.to_string());
 11175	                    cx.notify();
 11176	                });
 11177	            }
 11178	        })
 11179	        .detach();
 11180	    }
 11181	
 11182	    fn retry_composer_continuation(&mut self, _cx: &mut Context<Self>) {
 11183	        // Exact retry is owned by the input object model's empty submission path.
 11184	        // Until that shell is installed the native bar does not advertise retry
 11185	        // (`retry_available` remains false), so this event is unreachable.
 11186	    }
 11187	
 11188	    fn toggle_composer_command_menu(&mut self, cx: &mut Context<Self>) {
 11189	        let draft = self.composer_draft_text(cx);
 11190	        if detect_trigger(
 11191	            &draft,
 11192	            draft.len(),
 11193	            TriggerGuard {
 11194	                tier: GuardTier::Plain,
 11195	            },
 11196	        )
 11197	        .is_some()
 11198	        {
 11199	            cx.notify();
 11200	            return;
 11201	        }
 11202	        let mut next = draft;
 11203	        if !next.is_empty() && !next.ends_with([' ', '\n']) {
 11204	            next.push(' ');
 11205	        }
 11206	        next.push('/');
 11207	        self.composer.update(cx, |bar, cx| {
 11208	            bar.editor().update(cx, |input, cx| {
 11209	                input.set_draft(Draft::new(&next), cx);
 11210	            });
 11211	        });
 11212	        cx.notify();
 11213	    }
 11214	
 11215	    fn toggle_terminal(&mut self, _: &ToggleTerminal, _: &mut Window, cx: &mut Context<Self>) {
 11216	        self.terminal_sidebar.toggle_expanded();
 11217	        cx.notify();
 11218	    }
 11219	
 11220	    fn new_terminal(&mut self, _: &NewTerminal, window: &mut Window, cx: &mut Context<Self>) {
 11221	        self.open_terminal(None, window, cx);
 11222	    }
 11223	
 11224	    fn open_terminal(
 11225	        &mut self,
 11226	        shell_path: Option<String>,
 11227	        window: &mut Window,
 11228	        cx: &mut Context<Self>,
 11229	    ) {
 11230	        self.sync_terminal_session();
 11231	        let Some(service) = self.ensure_terminal_service(cx) else {
 11232	            self.terminal_error = Some("Host terminal controller is not connected".into());
 11233	            self.terminal_sidebar.layout.expanded = true;
 11234	            self.terminal_sidebar.hidden = false;
 11235	            cx.notify();
 11236	            return;
 11237	        };
 11238	        let guide_key = self
 11239	            .active_right_tab()
 11240	            .filter(|tab| tab.guide)
 11241	            .map(|tab| occurrence_key(&tab));
 11242	        let shell = shell_path.or_else(|| self.terminal_selected_shell.clone());
 11243	        if let Some(shell) = shell.as_deref() {
 11244	            service.select_shell(shell);
 11245	        }
 11246	        let content_id = uuid::Uuid::new_v4().to_string();
 11247	        let key = self.terminal_sidebar.open_content(
 11248	            "terminal",
 11249	            Some(format!("sidebar://terminal/{content_id}")),
 11250	            Some(content_id.clone()),
 11251	            None,
 11252	        );
 11253	        let session = self.terminal_sidebar.session_id.clone();
 11254	        let view = service.view(&session, &key, &content_id, None, shell);
 11255	        self.terminal_views
 11256	            .insert((session.clone(), key.clone()), Arc::clone(&view));
 11257	        self.terminal_presentations
 11258	            .entry((session, key.clone()))
 11259	            .or_default()
 11260	            .mount(&view);
 11261	        self.terminal_error = None;
 11262	        self.terminal_sidebar.layout.primary.active = Some(key.clone());
 11263	        if let Some(guide_key) = guide_key {
 11264	            self.terminal_sidebar.close(&guide_key);
 11265	            self.terminal_sidebar.layout.expanded = true;
 11266	            self.terminal_sidebar.hidden = false;
 11267	            self.terminal_sidebar.layout.primary.active = Some(key.clone());
 11268	        }
 11269	        self.sync_terminal_retention();
 11270	        self.ensure_terminal_watch();
 11271	        window.focus(&self.terminal_focus);
 11272	        cx.notify();
 11273	    }
 11274	
 11275	    fn ensure_terminal_service(&mut self, cx: &mut Context<Self>) -> Option<Arc<ClientTerminals>> {
 11276	        if self.terminals.is_none() {
 11277	            self.terminals = self.runtime.read(cx).terminals.clone();
 11278	        }
 11279	        self.terminals.clone()
 11280	    }
 11281	
 11282	    /// Start one menu-lifetime shell discovery. Like the oracle AbortSignal,
 11283	    /// dismissal invalidates late completion instead of publishing stale state.
 11284	    fn request_terminal_shells(&mut self, cx: &mut Context<Self>) {
 11285	        let Some(service) = self.ensure_terminal_service(cx) else {
 11286	            self.terminal_error = Some("Host terminal controller is not connected".into());
 11287	            self.terminal_shells_requested = false;
 11288	            return;
 11289	        };
 11290	        if let Some(cancellation) = self.terminal_shell_cancellation.take() {
 11291	            cancellation.abort("terminal shell menu superseded");
 11292	        }
 11293	        self.terminal_shells_generation = self.terminal_shells_generation.wrapping_add(1);
 11294	        let generation = self.terminal_shells_generation;
 11295	        let cancellation = TerminalCancelToken::new();
 11296	        self.terminal_shell_cancellation = Some(cancellation.clone());
 11297	        self.terminal_shells_requested = true;
 11298	        self.terminal_error = None;
 11299	        let session = self.terminal_sidebar.session_id.clone();
 11300	        let request_cancellation = cancellation.clone();
 11301	        cx.spawn(async move |entity, cx| {
 11302	            let result = service.launch_shells(&session, &request_cancellation).await;
 11303	            let _ = entity.update(cx, |this, cx| {
 11304	                if this.terminal_shells_generation != generation || cancellation.is_aborted() {
 11305	                    return;
 11306	                }
 11307	                match result {
 11308	                    Ok(choices) => {
 11309	                        this.terminal_shells = bounded_terminal_shells(choices.shells);
 11310	                        this.terminal_selected_shell = choices.selected_shell;
 11311	                        this.terminal_error = None;
 11312	                    }
 11313	                    Err(error) => {
 11314	                        this.terminal_error = Some(error);
 11315	                    }
 11316	                }
 11317	                this.terminal_shells_requested = false;
 11318	                this.terminal_shell_cancellation = None;
 11319	                cx.notify();
 11320	            });
 11321	        })
 11322	        .detach();
 11323	    }
 11324	
 11325	    fn close_terminal_shell_menu(&mut self) {
 11326	        if !self.terminal_shell_menu_open {
 11327	            return;
 11328	        }
 11329	        self.terminal_shell_menu_open = false;
 11330	        if let Some(cancellation) = self.terminal_shell_cancellation.take() {
 11331	            cancellation.abort("terminal shell menu closed");
 11332	        }
 11333	        self.terminal_shells_generation = self.terminal_shells_generation.wrapping_add(1);
 11334	        self.terminal_shells_requested = false;
 11335	    }
 11336	
 11337	    fn sync_terminal_session(&mut self) {
 11338	        let session = self.session_id.0.clone();
 11339	        if self.terminal_sidebar.session_id == session {
 11340	            return;
 11341	        }
 11342	        let previous = self.terminal_sidebar.session_id.clone();
 11343	        self.terminal_layouts
 11344	            .insert(previous, self.terminal_sidebar.layout.clone());
 11345	        self.terminal_sidebar.layout = self.terminal_layouts.remove(&session).unwrap_or_default();
 11346	        self.terminal_sidebar.session_id = session;
 11347	        self.terminal_sidebar.hidden = !self.terminal_sidebar.layout.expanded;
 11348	        self.sync_terminal_retention();
 11349	    }
 11350	
 11351	    fn terminal_content_for_key(&self, key: &str) -> Option<String> {
 11352	        let panes = [&self.terminal_sidebar.layout.primary]
 11353	            .into_iter()
 11354	            .chain(self.terminal_sidebar.layout.secondary.iter())
 11355	            .chain(self.terminal_sidebar.layout.floating.values());
 11356	        for pane in panes {
 11357	            if let Some(tab) = pane.tabs.iter().find(|tab| occurrence_key(tab) == key) {
 11358	                return tab.content_key.clone();
 11359	            }
 11360	        }
 11361	        None
 11362	    }
 11363	
 11364	    fn ensure_terminal_view(&mut self, key: &str) -> Option<Arc<TerminalView>> {
 11365	        let session = self.terminal_sidebar.session_id.clone();
 11366	        let cache_key = (session.clone(), key.to_owned());
 11367	        if let Some(view) = self.terminal_views.get(&cache_key) {
 11368	            return Some(Arc::clone(view));
 11369	        }
 11370	        let content_id = self.terminal_content_for_key(key)?;
 11371	        let service = self.terminals.clone()?;
 11372	        let view = service.view(&session, key, &content_id, None, None);
 11373	        self.terminal_views
 11374	            .insert(cache_key.clone(), Arc::clone(&view));
 11375	        self.terminal_presentations
 11376	            .entry(cache_key)
 11377	            .or_default()
 11378	            .mount(&view);
 11379	        Some(view)
 11380	    }
 11381	
 11382	    fn select_terminal_tab(&mut self, key: &str) {
 11383	        if self
 11384	            .terminal_sidebar
 11385	            .layout
 11386	            .primary
 11387	            .tabs
 11388	            .iter()
 11389	            .any(|tab| occurrence_key(tab) == key)
 11390	        {
 11391	            self.terminal_sidebar.layout.primary.active = Some(key.into());
 11392	        } else if let Some(secondary) = &mut self.terminal_sidebar.layout.secondary
 11393	            && secondary.tabs.iter().any(|tab| occurrence_key(tab) == key)
 11394	        {
 11395	            secondary.active = Some(key.into());
 11396	        } else {
 11397	            for pane in self.terminal_sidebar.layout.floating.values_mut() {
 11398	                if pane.tabs.iter().any(|tab| occurrence_key(tab) == key) {
 11399	                    pane.active = Some(key.into());
 11400	                    break;
 11401	                }
 11402	            }
 11403	        }
 11404	        if self
 11405	            .right_tab(key)
 11406	            .is_some_and(|tab| tab.id == "terminal" || tab.page == "terminal")
 11407	        {
 11408	            let _ = self.ensure_terminal_view(key);
 11409	        }
 11410	    }
 11411	
 11412	    fn close_terminal_tab(&mut self, key: &str) {
 11413	        let session = self.terminal_sidebar.session_id.clone();
 11414	        let kind = self.right_tab(key).map(|tab| tab.id);
 11415	        let content_id = self.terminal_content_for_key(key);
 11416	        if kind.as_deref() == Some("terminal")
 11417	            && let (Some(service), Some(content_id)) = (self.terminals.clone(), content_id)
 11418	        {
 11419	            service.close(&session, key, &content_id, None);
 11420	        }
 11421	        if kind.as_deref() == Some("browser") {
 11422	            self.browser_store.borrow_mut().forget(key);
 11423	        }
 11424	        self.browser_views.remove(key);
 11425	        if self.right_tab_menu.as_deref() == Some(key) {
 11426	            self.right_tab_menu = None;
 11427	        }
 11428	        if self
 11429	            .terminal_rename
 11430	            .as_ref()
 11431	            .is_some_and(|(rename_key, _, _)| rename_key == key)
 11432	        {
 11433	            self.terminal_rename = None;
 11434	        }
 11435	        if let Some(presentation) = self
 11436	            .terminal_presentations
 11437	            .get_mut(&(session.clone(), key.to_owned()))
 11438	        {
 11439	            presentation.unmount();
 11440	        }
 11441	        self.terminal_presentations
 11442	            .remove(&(session.clone(), key.to_owned()));
 11443	        self.terminal_views
 11444	            .remove(&(session.clone(), key.to_owned()));
 11445	        self.terminal_scrolls.remove(&(session, key.to_owned()));
 11446	        self.terminal_sidebar.close(key);
 11447	        self.sync_terminal_retention();
 11448	    }
 11449	
 11450	    fn right_tab_closeable(&self, key: &str) -> bool {
 11451	        let Some(tab) = self.right_tab(key) else {
 11452	            return false;
 11453	        };
 11454	        if !(tab.guide || tab.id == "guide") {
 11455	            return true;
 11456	        }
 11457	        let docked_count = [&self.terminal_sidebar.layout.primary]
 11458	            .into_iter()
 11459	            .chain(self.terminal_sidebar.layout.secondary.iter())
 11460	            .map(|pane| pane.tabs.len())
 11461	            .sum::<usize>();
 11462	        docked_count != 1
 11463	    }
 11464	
 11465	    fn right_tab(&self, key: &str) -> Option<SidebarTabState> {
 11466	        [&self.terminal_sidebar.layout.primary]
 11467	            .into_iter()
 11468	            .chain(self.terminal_sidebar.layout.secondary.iter())
 11469	            .chain(self.terminal_sidebar.layout.floating.values())
 11470	            .flat_map(|pane| pane.tabs.iter())
 11471	            .find(|tab| occurrence_key(tab) == key)
 11472	            .cloned()
 11473	    }
 11474	
 11475	    fn active_right_tab(&self) -> Option<SidebarTabState> {
 11476	        let layout = &self.terminal_sidebar.layout;
 11477	        layout
 11478	            .primary
 11479	            .active
 11480	            .as_deref()
 11481	            .and_then(|key| self.right_tab(key))
 11482	            .or_else(|| {
 11483	                layout
 11484	                    .secondary
 11485	                    .as_ref()
 11486	                    .and_then(|pane| pane.active.as_deref())
 11487	                    .and_then(|key| self.right_tab(key))
 11488	            })
 11489	            .or_else(|| {
 11490	                layout
 11491	                    .floating
 11492	                    .values()
 11493	                    .filter_map(|pane| pane.active.as_deref())
 11494	                    .find_map(|key| self.right_tab(key))
 11495	            })
 11496	    }
 11497	
 11498	    fn right_pane(&self, pane_id: &str) -> Option<SidebarPaneState> {
 11499	        if self.terminal_sidebar.layout.primary.id == pane_id {
 11500	            return Some(self.terminal_sidebar.layout.primary.clone());
 11501	        }
 11502	        if let Some(secondary) = &self.terminal_sidebar.layout.secondary
 11503	            && secondary.id == pane_id
 11504	        {
 11505	            return Some(secondary.clone());
 11506	        }
 11507	        self.terminal_sidebar.layout.floating.get(pane_id).cloned()
 11508	    }
 11509	
 11510	    fn right_tab_in_pane(&self, pane: &SidebarPaneState) -> Option<SidebarTabState> {
 11511	        pane.active
 11512	            .as_deref()
 11513	            .and_then(|key| pane.tabs.iter().find(|tab| occurrence_key(tab) == key))
 11514	            .cloned()
 11515	    }
 11516	
 11517	    fn terminal_for_key(&mut self, key: &str) -> Option<(String, Arc<TerminalView>)> {
 11518	        let tab = self.right_tab(key)?;
 11519	        if tab.id != "terminal" && tab.page != "terminal" {
 11520	            return None;
 11521	        }
 11522	        let view = self.ensure_terminal_view(key)?;
 11523	        Some((key.to_owned(), view))
 11524	    }
 11525	
 11526	    fn active_terminal(&mut self) -> Option<(String, Arc<TerminalView>)> {
 11527	        let tab = self.active_right_tab()?;
 11528	        let key = occurrence_key(&tab);
 11529	        self.terminal_for_key(&key)
 11530	    }
 11531	
 11532	    fn open_dock_page(&mut self, kind: &str, title: String) -> String {
 11533	        let existing = [&self.terminal_sidebar.layout.primary]
 11534	            .into_iter()
 11535	            .chain(self.terminal_sidebar.layout.secondary.iter())
 11536	            .chain(self.terminal_sidebar.layout.floating.values())
 11537	            .flat_map(|pane| pane.tabs.iter())
 11538	            .find(|tab| tab.id == kind)
 11539	            .map(occurrence_key);
 11540	        if let Some(key) = existing {
 11541	            self.select_terminal_tab(&key);
 11542	            self.terminal_sidebar.layout.expanded = true;
 11543	            self.terminal_sidebar.hidden = false;
 11544	            return key;
 11545	        }
 11546	        let guide_key = self
 11547	            .active_right_tab()
 11548	            .filter(|tab| tab.guide)
 11549	            .map(|tab| occurrence_key(&tab));
 11550	        let content = uuid::Uuid::new_v4().to_string();
 11551	        let key = self.terminal_sidebar.open_content(
 11552	            kind,
 11553	            Some(format!("sidebar://{kind}/{content}")),
 11554	            Some(content),
 11555	            Some(title),
 11556	        );
 11557	        if let Some(guide_key) = guide_key {
 11558	            self.terminal_sidebar.close(&guide_key);
 11559	            self.terminal_sidebar.layout.expanded = true;
 11560	            self.terminal_sidebar.hidden = false;
 11561	            self.terminal_sidebar.layout.primary.active = Some(key.clone());
 11562	        }
 11563	        key
 11564	    }
 11565	
 11566	    fn open_files_page(&mut self) -> String {
 11567	        self.files_open = true;
 11568	        self.open_dock_page("files", "Files".into())
 11569	    }
 11570	
 11571	    fn open_browser_page(&mut self) -> String {
 11572	        self.open_dock_page("browser", "Browser".into())
 11573	    }
 11574	
 11575	    fn ensure_browser_view(&mut self, key: &str, cx: &mut Context<Self>) -> Entity<BrowserTabView> {
 11576	        if let Some(view) = self.browser_views.get(key) {
 11577	            return view.clone();
 11578	        }
 11579	        let initial = self.browser_store.borrow().by_tab.get(key).cloned();
 11580	        let controller = BrowserController::new(
 11581	            key,
 11582	            "https://app.deepseek.local",
 11583	            initial,
 11584	            self.browser_store.clone(),
 11585	        );
 11586	        let view = cx.new(|cx| BrowserTabView::new(controller, cx));
 11587	        self.browser_views.insert(key.to_owned(), view.clone());
 11588	        view
 11589	    }
 11590	
 11591	    /// Begin the oracle's inline terminal-title editor. Dockkit owns the drag
 11592	    /// gesture, so the double-click itself neither starts a drag nor selects the tab twice.
 11593	    fn begin_terminal_rename(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
 11594	        let Some((key, view)) = self.terminal_for_key(key) else {
 11595	            return;
 11596	        };
 11597	        let state = view.state.get_snapshot();
 11598	        let title = state
 11599	            .title
 11600	            .clone()
 11601	            .or_else(|| state.info.as_ref().map(|info| info.title.clone()))
 11602	            .or_else(|| self.right_tab(&key).and_then(|tab| tab.title))
 11603	            .unwrap_or_else(|| terminal_copy(cx, "title", &[]).to_string());
 11604	        self.terminal_rename = Some((key, title.clone(), title));
 11605	        self.right_tab_menu = None;
 11606	        window.focus(&self.terminal_rename_focus);
 11607	        cx.notify();
 11608	    }
 11609	
 11610	    fn cancel_terminal_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
 11611	        if self.terminal_rename.take().is_some() {
 11612	            window.focus(&self.terminal_focus);
 11613	            cx.notify();
 11614	        }
 11615	    }
 11616	
 11617	    fn commit_terminal_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
 11618	        let Some((key, original, draft)) = self.terminal_rename.take() else {
 11619	            return;
 11620	        };
 11621	        if let Some(next) = rename_commit(&draft, &original)
 11622	            && let Some((_, view)) = self.terminal_for_key(&key)
 11623	        {
 11624	            let runtime = self.runtime_handle.clone();
 11625	            runtime.spawn(async move {
 11626	                let _ = view.rename(&next).await;
 11627	            });
 11628	        }
 11629	        window.focus(&self.terminal_focus);
 11630	        cx.notify();
 11631	    }
 11632	
 11633	    fn terminal_rename_key(
 11634	        &mut self,
 11635	        event: &KeyDownEvent,
 11636	        window: &mut Window,
 11637	        cx: &mut Context<Self>,
 11638	    ) {
 11639	        let key = event.keystroke.key.as_str();
 11640	        match key {
 11641	            "enter" => self.commit_terminal_rename(window, cx),
 11642	            "escape" => self.cancel_terminal_rename(window, cx),
 11643	            "backspace" => {
 11644	                if let Some((_, _, draft)) = &mut self.terminal_rename {
 11645	                    draft.pop();
 11646	                }
 11647	                cx.notify();
 11648	            }
 11649	            _ if (event.keystroke.modifiers.platform || event.keystroke.modifiers.control)
 11650	                && key.eq_ignore_ascii_case("v") =>
 11651	            {
 11652	                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
 11653	                    && let Some((_, _, draft)) = &mut self.terminal_rename
 11654	                {
 11655	                    for ch in text.chars() {
 11656	                        if draft.chars().count() < 120 {
 11657	                            draft.push(ch);
 11658	                        }
 11659	                    }
 11660	                }
 11661	                cx.notify();
 11662	            }
 11663	            _ if event.keystroke.modifiers.platform || event.keystroke.modifiers.control => {}
 11664	            _ => {
 11665	                if let Some(text) = event.keystroke.key_char.as_deref()
 11666	                    && let Some((_, _, draft)) = &mut self.terminal_rename
 11667	                {
 11668	                    for ch in text.chars() {
 11669	                        if draft.chars().count() < 120 && !ch.is_control() {
 11670	                            draft.push(ch);
 11671	                        }
 11672	                    }
 11673	                    cx.notify();
 11674	                }
 11675	            }
 11676	        }
 11677	        cx.stop_propagation();
 11678	    }
 11679	
 11680	    fn write_terminal_input(&mut self, data: &str, typed: bool, cx: &mut Context<Self>) {
 11681	        let Some((_, view)) = self.active_terminal() else {
 11682	            return;
 11683	        };
 11684	        view.write(data, typed);
 11685	        cx.notify();
 11686	    }
 11687	
 11688	    fn terminal_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
 11689	        let ks = &event.keystroke;
 11690	        let paste =
 11691	            (ks.modifiers.platform || ks.modifiers.control) && ks.key.eq_ignore_ascii_case("v");
 11692	        if paste {
 11693	            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
 11694	                self.write_terminal_input(&text, true, cx);
 11695	            }
 11696	            cx.stop_propagation();
 11697	            return;
 11698	        }
 11699	        if ks.modifiers.platform || ks.modifiers.alt {
 11700	            return;
 11701	        }
 11702	        let data = if ks.modifiers.control && ks.key.len() == 1 {
 11703	            let byte = ks.key.as_bytes()[0].to_ascii_lowercase();
 11704	            match byte {
 11705	                b'a'..=b'z' => Some(char::from(byte - b'a' + 1).to_string()),
 11706	                b'[' => Some("\x1b".into()),
 11707	                b'\\' => Some("\x1c".into()),
 11708	                b']' => Some("\x1d".into()),
 11709	                _ => None,
 11710	            }
 11711	        } else {
 11712	            match ks.key.as_str() {
 11713	                "enter" => Some("\r".into()),
 11714	                "backspace" => Some("\x7f".into()),
 11715	                "tab" => Some("\t".into()),
 11716	                "escape" => Some("\x1b".into()),
 11717	                "up" => Some("\x1b[A".into()),
 11718	                "down" => Some("\x1b[B".into()),
 11719	                "right" => Some("\x1b[C".into()),
 11720	                "left" => Some("\x1b[D".into()),
 11721	                "home" => Some("\x1b[H".into()),
 11722	                "end" => Some("\x1b[F".into()),
 11723	                "pageup" => Some("\x1b[5~".into()),
 11724	                "pagedown" => Some("\x1b[6~".into()),
 11725	                "delete" => Some("\x1b[3~".into()),
 11726	                _ => ks.key_char.clone(),
 11727	            }
 11728	        };
 11729	        let Some(data) = data else {
 11730	            return;
 11731	        };
 11732	        let typed = dsh_client_ui_sidebar_terminal::units::u168c::is_typed_input(&data, 0);
 11733	        self.write_terminal_input(&data, typed, cx);
 11734	        cx.stop_propagation();
 11735	    }
 11736	
 11737	    fn close_key_in_layout(layout: &mut SidebarRightLayout, key: &str) -> bool {
 11738	        let mut closed = close_tab(&mut layout.primary, key).is_some();
 11739	        if let Some(secondary) = &mut layout.secondary {
 11740	            closed |= close_tab(secondary, key).is_some();
 11741	        }
 11742	        let floating: Vec<_> = layout.floating.keys().cloned().collect();
 11743	        for id in floating {
 11744	            if let Some(pane) = layout.floating.get_mut(&id) {
 11745	                closed |= close_tab(pane, key).is_some();
 11746	                if pane.tabs.is_empty() {
 11747	                    layout.floating.remove(&id);
 11748	                }
 11749	            }
 11750	        }
 11751	        if closed {
 11752	            layout.revision += 1;
 11753	        }
 11754	        closed
 11755	    }
 11756	
 11757	    fn terminal_layout_mut(&mut self, session: &str) -> &mut SidebarRightLayout {
 11758	        if self.terminal_sidebar.session_id == session {
 11759	            &mut self.terminal_sidebar.layout
 11760	        } else {
 11761	            self.terminal_layouts
 11762	                .entry(session.to_owned())
 11763	                .or_insert_with(SidebarRightLayout::default)
 11764	        }
 11765	    }
 11766	
 11767	    fn apply_terminal_roster(&mut self, session: String, terminals: Vec<WebTerminalInfo>) {
 11768	        let Some(service) = self.terminals.clone() else {
 11769	            return;
 11770	        };
 11771	        let listed: BTreeSet<String> = terminals.iter().map(|info| info.id.clone()).collect();
 11772	        let controlled: BTreeSet<String> = terminals
 11773	            .iter()
 11774	            .filter(|info| {
 11775	                info.origin == HostTerminalParty::Agent && info.control == HostTerminalParty::Agent
 11776	            })
 11777	            .map(|info| info.id.clone())
 11778	            .collect();
 11779	        let ended: BTreeSet<String> = self
 11780	            .terminal_agent_controlled
 11781	            .get(&session)
 11782	            .cloned()
 11783	            .unwrap_or_default()
 11784	            .difference(&listed)
 11785	            .cloned()
 11786	            .collect();
 11787	        self.terminal_agent_controlled
 11788	            .insert(session.clone(), controlled);
 11789	
 11790	        if !ended.is_empty() {
 11791	            let mut closing = Vec::new();
 11792	            {
 11793	                let layout = self.terminal_layout_mut(&session);
 11794	                let panes = [&layout.primary]
 11795	                    .into_iter()
 11796	                    .chain(layout.secondary.iter())
 11797	                    .chain(layout.floating.values());
 11798	                for pane in panes {
 11799	                    for tab in &pane.tabs {
 11800	                        if tab.page != "terminal" {
 11801	                            continue;
 11802	                        }
 11803	                        let bound = tab
 11804	                            .content_key
 11805	                            .as_deref()
 11806	                            .and_then(|content| service.bound_terminal(&session, content));
 11807	                        if bound.is_some_and(|id| ended.contains(&id)) {
 11808	                            closing.push(occurrence_key(tab));
 11809	                        }
 11810	                    }
 11811	                }
 11812	            }
 11813	            for key in closing {
 11814	                let layout = self.terminal_layout_mut(&session);
 11815	                Self::close_key_in_layout(layout, &key);
 11816	                self.terminal_views.remove(&(session.clone(), key.clone()));
 11817	                self.terminal_presentations
 11818	                    .remove(&(session.clone(), key.clone()));
 11819	                self.terminal_scrolls
 11820	                    .remove(&(session.clone(), key.clone()));
 11821	            }
 11822	        }
 11823	
 11824	        for info in terminals {
 11825	            if info.origin != HostTerminalParty::Agent
 11826	                || info.state != HostTerminalProcessState::Running
 11827	                || service.is_represented(&session, &info.id)
 11828	            {
 11829	                continue;
 11830	            }
 11831	            let content_id = uuid::Uuid::new_v4().to_string();
 11832	            let mut tab = SidebarTabState::new(
 11833	                "terminal",
 11834	                "terminal",
 11835	                Some(format!("sidebar://terminal/{content_id}")),
 11836	            );
 11837	            tab.content_key = Some(content_id.clone());
 11838	            let key = {
 11839	                let layout = self.terminal_layout_mut(&session);
 11840	                let key = open_tab(&mut layout.primary, tab);
 11841	                layout.expanded = true;
 11842	                layout.revision += 1;
 11843	                key
 11844	            };
 11845	            service.bind(&session, &content_id, &info.id);
 11846	            if self.terminal_sidebar.session_id == session {
 11847	                self.terminal_sidebar.hidden = false;
 11848	                let _ = self.ensure_terminal_view(&key);
 11849	            }
 11850	        }
 11851	        self.sync_terminal_retention();
 11852	    }
 11853	
 11854	    fn ensure_terminal_watch(&mut self) {
 11855	        let Some(service) = self.terminals.clone() else {
 11856	            return;
 11857	        };
 11858	        let session = self.terminal_sidebar.session_id.clone();
 11859	        self.terminal_watches
 11860	            .retain(|watched, _| watched == &session);
 11861	        if self.terminal_watches.contains_key(&session) {
 11862	            return;
 11863	        }
 11864	        let sender = self.terminal_roster_sender.clone();
 11865	        let watched = session.clone();
 11866	        let listener: dsh_api_terminal_controller::units::u004c::roster::TerminalRosterListener =
 11867	            Arc::new(move |terminals| {
 11868	                let _ = sender.send((watched.clone(), terminals.to_vec()));
 11869	            });
 11870	        let watch = service.watch(&session, listener);
 11871	        self.terminal_watches.insert(session, watch);
 11872	    }
 11873	
 11874	    fn sync_terminal_retention(&self) {
 11875	        let Some(service) = self.terminals.clone() else {
 11876	            return;
 11877	        };
 11878	        let mut layouts = self.terminal_layouts.clone();
 11879	        layouts.insert(
 11880	            self.terminal_sidebar.session_id.clone(),
 11881	            self.terminal_sidebar.layout.clone(),
 11882	        );
 11883	        let mut tabs = Vec::new();
 11884	        for (session, layout) in layouts {
 11885	            let panes = [&layout.primary]
 11886	                .into_iter()
 11887	                .chain(layout.secondary.iter())
 11888	                .chain(layout.floating.values());
 11889	            for pane in panes {
 11890	                for tab in &pane.tabs {
 11891	                    if tab.page != "terminal" && tab.id != "terminal" {
 11892	                        continue;
 11893	                    }
 11894	                    if let Some(content_id) = tab.content_key.clone() {
 11895	                        tabs.push(TerminalOpenTab {
 11896	                            session_id: session.clone(),
 11897	                            tab_id: occurrence_key(tab),
 11898	                            content_id,
 11899	                        });
 11900	                    }
 11901	                }
 11902	            }
 11903	        }
 11904	        service.retain_tabs(tabs);
 11905	    }
 11906	
 11907	    fn terminal_fingerprint(&self) -> u64 {
 11908	        use std::hash::{Hash, Hasher};
 11909	        let mut hash = std::collections::hash_map::DefaultHasher::new();
 11910	        for view in self.terminal_views.values() {
 11911	            let state = view.state.get_snapshot();
 11912	            format!("{:?}", state.phase).hash(&mut hash);
 11913	            state.writable.hash(&mut hash);
 11914	            state.error.hash(&mut hash);
 11915	            state
 11916	                .render
 11917	                .as_ref()
 11918	                .map(|render| render.revision)
 11919	                .hash(&mut hash);
 11920	            if let Some(info) = state.info.as_ref() {
 11921	                format!(
 11922	                    "{:?}/{:?}/{:?}/{}/{}/{}",
 11923	                    info.state, info.control, info.sandbox_mode, info.cols, info.rows, info.title
 11924	                )
 11925	                .hash(&mut hash);
 11926	            }
 11927	        }
 11928	        hash.finish()
 11929	    }
 11930	
 11931	    fn start_terminal_pump(&mut self, cx: &mut Context<Self>) {
 11932	        if self.terminal_pump_started {
 11933	            return;
 11934	        }
 11935	        self.terminal_pump_started = true;
 11936	        cx.spawn(async move |view, cx| {
 11937	            let mut last = 0_u64;
 11938	            loop {
 11939	                Timer::after(Duration::from_millis(50)).await;
 11940	                let updated = view.update(cx, |this, cx| {
 11941	                    let mut dirty = false;
 11942	                    while let Ok((session, terminals)) = this.terminal_roster_receiver.try_recv() {
 11943	                        this.apply_terminal_roster(session, terminals);
 11944	                        dirty = true;
 11945	                    }
 11946	                    for (key, view) in &this.terminal_views {
 11947	                        if let Some(presentation) = this.terminal_presentations.get_mut(key) {
 11948	                            presentation.mount(view);
 11949	                            let host_state = view.state.get_snapshot();
 11950	                            if presentation.apply_render(view.as_ref(), &host_state) {
 11951	                                dirty = true;
 11952	                            }
 11953	                        }
 11954	                    }
 11955	                    let fingerprint = this.terminal_fingerprint();
 11956	                    if dirty || fingerprint != last {
 11957	                        last = fingerprint;
 11958	                        cx.notify();
 11959	                    }
 11960	                });
 11961	                if updated.is_err() {
 11962	                    break;
 11963	                }
 11964	            }
 11965	        })
 11966	        .detach();
 11967	    }
 11968	
 11969	    fn send(&mut self, _: &SendMessage, _: &mut Window, cx: &mut Context<Self>) {
 11970	        self.submit_composer(false, cx);
 11971	    }
 11972	
 11973	    fn sidebar_toggle(&self, wide: bool, cx: &mut Context<Self>) -> impl IntoElement {
 11974	        let label = cx.t(
 11975	            ns::SIDEBAR,
 11976	            if self.sidebar_open {
 11977	                "toggle.collapse"
 11978	            } else {
 11979	                "toggle.open"
 11980	            },
 11981	        );
 11982	        let size = if wide {
 11983	            sb::ICON_BUTTON
 11984	        } else {
 11985	            sb::RAIL_BUTTON
 11986	        };
 11987	        let p = cx.theme().palette;
 11988	        let button = if wide {
 11989	            icon_button("sidebar-toggle", "panel-left-outline", 16.0, cx)
 11990	        } else {
 11991	            div()
 11992	                .id("sidebar-toggle")
 11993	                .group("rail-toggle")
 11994	                .flex()
 11995	                .items_center()
 11996	                .justify_center()
 11997	                .size(px(size))
 11998	                .rounded(px(radius::MD))
 11999	                .cursor_pointer()
 12000	                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
 12001	                .child(
 12002	                    div()
 12003	                        .group_hover("rail-toggle", |s| s.invisible())
 12004	                        .child(FishLogo::new(sb::BRAND_MARK)),
 12005	                )
 12006	                .child(
 12007	                    div()
 12008	                        .absolute()
 12009	                        .invisible()
 12010	                        .group_hover("rail-toggle", |s| s.visible())
 12011	                        .child(icon("panel-left-outline").size(18.0)),
 12012	                )
 12013	        };
 12014	        let disconnected = self.runtime.read(cx).session_client.is_none()
 12015	            && matches!(
 12016	                self.connection_indicator,
 12017	                Some(ConnectionIndicatorState::Connecting | ConnectionIndicatorState::Disconnected)
 12018	            );
 12019	        let button = if let Some(badge) = desktop_shell::views::render_desktop_update_badge(
 12020	            &self.settings_desktop_update,
 12021	            disconnected,
 12022	            cx.global::<Catalog>().locale(),
 12023	            cx,
 12024	        ) {
 12025	            button.child(badge)
 12026	        } else {
 12027	            button
 12028	        };
 12029	        button
 12030	            .relative()
 12031	            .track_focus(&self.toggle_focus)
 12032	            .focus_ring_inset(cx)
 12033	            .tooltip(move |_, cx| cx.new(|_| Tooltip(label.clone())).into())
 12034	            .on_click(
 12035	                cx.listener(|this, _, window, cx| this.toggle_sidebar(&ToggleSidebar, window, cx)),
 12036	            )
 12037	    }
 12038	
 12039	    fn new_session_button(&self, wide: bool, cx: &mut Context<Self>) -> impl IntoElement {
 12040	        let theme = cx.theme();
 12041	        let p = theme.palette;
 12042	        let glass = theme.platform.has_vibrancy();
 12043	        let (fill, hover) = if glass {
 12044	            (
 12045	                p.specific_sidebar_glass_fill,
 12046	                p.specific_sidebar_glass_hover,
 12047	            )
 12048	        } else {
 12049	            (p.alias_button_elevated_fill, p.alias_button_floating_hover)
 12050	        };
 12051	        let label = cx.t(ns::SIDEBAR, "session.new");
 12052	        let base = div()
 12053	            .id("new-session")
 12054	            .flex()
 12055	            .items_center()
 12056	            .justify_center()
 12057	            .overflow_hidden()
 12058	            .cursor_pointer()
 12059	            .border(px(sb::NEW_SESSION_BORDER))
 12060	            .border_color(p.alias_border_l3)
 12061	            .bg(fill)
 12062	            .hover(move |s| s.bg(hover))
 12063	            .text_color(p.alias_label_primary)
 12064	            .track_focus(&self.new_session_focus)
 12065	            .focus_ring(cx)
 12066	            .on_click(cx.listener(|this, _, window, cx| this.new_session(&NewSession, window, cx)));
 12067	        if wide {
 12068	            base.flex_1()
 12069	                .min_w_0()
 12070	                .gap(px(sb::LABEL_GAP))
 12071	                .h(px(sb::NEW_SESSION_HEIGHT))
 12072	                .px(px(sb::NEW_SESSION_PADDING_X))
 12073	                .py(px(sb::NEW_SESSION_PADDING_Y))
 12074	                .rounded(px(radius::MD))
 12075	                .text_size(px(sb::FONT_SIZE))
 12076	                .font_weight(FontWeight::MEDIUM)
 12077	                .line_height(px(sb::NEW_SESSION_LINE_HEIGHT))
 12078	                .child(
 12079	                    icon("new-chat-outline")
 12080	                        .medium()
 12081	                        .size(16.0)
 12082	                        .color(p.alias_label_primary),
 12083	                )
 12084	                .child(truncated(label))
 12085	        } else {
 12086	            base.size(px(sb::RAIL_BUTTON))
 12087	                .rounded(px(radius::MD))
 12088	                .child(
 12089	                    icon("new-chat-outline")
 12090	                        .size(18.0)
 12091	                        .color(p.alias_label_primary),
 12092	                )
 12093	        }
 12094	    }
 12095	
 12096	    fn brand(&self, cx: &mut Context<Self>) -> impl IntoElement {
 12097	        let theme = cx.theme();
 12098	        let p = theme.palette;
 12099	        div()
 12100	            .flex()
 12101	            .flex_1()
 12102	            .min_w_0()
 12103	            .items_center()
 12104	            .gap(px(5.0))
 12105	            .child(FishLogo::new(sb::BRAND_MARK))
 12106	            .child(
 12107	                truncated(cx.t(ns::COMMON, "brand.localBuild"))
 12108	                    .h(px(sb::BRAND_NAME_LINE_HEIGHT))
 12109	                    .text_size(px(17.0))
 12110	                    .line_height(px(sb::BRAND_NAME_LINE_HEIGHT))
 12111	                    .font_weight(FontWeight::SEMIBOLD)
 12112	                    .text_color(p.alias_label_primary),
 12113	            )
 12114	    }
 12115	
 12116	    fn panel_navigation(&self, wide: bool, window: &mut Window, cx: &App) -> Div {
 12117	        let p = cx.theme().palette;
 12118	        let mut list = div()
 12119	            .flex()
 12120	            .flex_col()
 12121	            .w_full()
 12122	            .gap(px(if wide { 2.0 } else { 12.0 }))
 12123	            .mb(px(if wide { 8.0 } else { 12.0 }));
 12124	        if !wide {
 12125	            list = list.items_center();
 12126	        }
 12127	        let pinned_panel_count = self
 12128	            .sidebar_state
 12129	            .visible_pinned_panels(&self.sidebar_panels)
 12130	            .len();
 12131	        for panel in self
 12132	            .sidebar_state
 12133	            .visible_pinned_panels(&self.sidebar_panels)
 12134	        {
 12135	            let active = self.sidebar_state.active_panel_id.as_deref() == Some(panel.id.as_str());
 12136	            let dispatch = self.sidebar_dispatch.clone();
 12137	            let id = panel.id.clone();
 12138	            let glyph = panel.icon_glyph;
 12139	            let language = cx.global::<Catalog>().locale().code();
 12140	            let label = match panel.id.as_str() {
 12141	                "plugins" => plugin_copy(language, "panel", &[]),
 12142	                "schedules" => ScheduleCopy::manager(language).template("panel").to_owned(),
 12143	                _ => panel.label.clone(),
 12144	            };
 12145	            let unpin_id = panel.id.clone();
 12146	            let unpin_dispatch = self.sidebar_dispatch.clone();
 12147	            let more_focus = self.sidebar_more_focus.anchor.clone();
 12148	            let mut row = div()
 12149	                .id(SharedString::from(format!("sidebar-panel-{}", panel.id)))
 12150	                .group("sidebar-panel-row")
 12151	                .relative()
 12152	                .flex()
 12153	                .items_center()
 12154	                .justify_center()
 12155	                .rounded(px(radius::MD))
 12156	                .cursor_pointer()
 12157	                .when(active, |d| d.bg(p.alias_interactive_bg_hover))
 12158	                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
 12159	                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
 12160	                    dispatch(SidebarAction::SelectPanel(id.clone()), window, cx);
 12161	                })
 12162	                .child(
 12163	                    icon(glyph)
 12164	                        .size(if wide { 16.0 } else { 18.0 })
 12165	                        .color(if active {
 12166	                            p.alias_label_primary
 12167	                        } else {
 12168	                            p.alias_label_secondary
 12169	                        }),
 12170	                );
 12171	            if wide && panel.id != sidebar_shell::FIXED_PANEL_ID {
 12172	                row = row.child(
 12173	                    div()
 12174	                        .id(SharedString::from(format!(
 12175	                            "sidebar-panel-unpin-{}",
 12176	                            panel.id
 12177	                        )))
 12178	                        .absolute()
 12179	                        .right(px(6.0))
 12180	                        .top(px(6.0))
 12181	                        .flex()
 12182	                        .items_center()
 12183	                        .justify_center()
 12184	                        .size(px(22.0))
 12185	                        .rounded(px(radius::XS))
 12186	                        .opacity(0.0)
 12187	                        .group_hover("sidebar-panel-row", |style| style.opacity(1.0))
 12188	                        .hover(move |style| style.bg(p.alias_interactive_bg_active))
 12189	                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
 12190	                            cx.stop_propagation();
 12191	                            window.focus(&more_focus);
 12192	                            unpin_dispatch(
 12193	                                SidebarAction::SetPinned {
 12194	                                    id: unpin_id.clone(),
 12195	                                    pinned: false,
 12196	                                },
 12197	                                window,
 12198	                                cx,
 12199	                            );
 12200	                        })
 12201	                        .child(icon("pin-fill").size(14.0).color(p.alias_label_tertiary)),
 12202	                );
 12203	            }
 12204	            if wide {
 12205	                list = list.child(
 12206	                    row.h(px(32.0))
 12207	                        .w_full()
 12208	                        .px(px(sb::ROW_PADDING - sb::PAINT_INSET))
 12209	                        .justify_start()
 12210	                        .gap(px(sb::LABEL_GAP))
 12211	                        .child(
 12212	                            truncated(label)
 12213	                                .text_size(px(sb::FONT_SIZE))
 12214	                                .line_height(px(22.0))
 12215	                                .text_color(if active {
 12216	                                    p.alias_label_primary
 12217	                                } else {
 12218	                                    p.alias_label_secondary
 12219	                                }),
 12220	                        ),
 12221	                );
 12222	            } else {
 12223	                list = list.child(row.size(px(sb::RAIL_BUTTON)));
 12224	            }
 12225	        }
 12226	        if self.sidebar_state.has_entry_actions {
 12227	            let dispatch = self.sidebar_dispatch.clone();
 12228	            let more = div()
 12229	                .id(if wide {
 12230	                    "sidebar-more"
 12231	                } else {
 12232	                    "sidebar-rail-more"
 12233	                })
 12234	                .track_focus(&self.sidebar_more_focus.anchor)
 12235	                .flex()
 12236	                .items_center()
 12237	                .justify_center()
 12238	                .rounded(px(radius::MD))
 12239	                .cursor_pointer()
 12240	                .when(self.sidebar_state.more_open, |d| {
 12241	                    d.bg(p.alias_interactive_bg_hover)
 12242	                })
 12243	                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
 12244	                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
 12245	                    dispatch(SidebarAction::ToggleMoreMenu, window, cx);
 12246	                })
 12247	                .child(
 12248	                    icon("apps-add-outline")
 12249	                        .size(if wide { 16.0 } else { 18.0 })
 12250	                        .color(p.alias_label_secondary),
 12251	                );
 12252	            list = list.child(if wide {
 12253	                more.h(px(32.0))
 12254	                    .w_full()
 12255	                    .px(px(sb::ROW_PADDING - sb::PAINT_INSET))
 12256	                    .justify_start()
 12257	                    .gap(px(sb::LABEL_GAP))
 12258	                    .child(
 12259	                        div()
 12260	                            .whitespace_nowrap()
 12261	                            .text_size(px(sb::FONT_SIZE))
 12262	                            .line_height(px(22.0))
 12263	                            .text_color(p.alias_label_secondary)
 12264	                            .child(sidebar_shell::t(
 12265	                                cx.global::<Catalog>().locale(),
 12266	                                "panels.more",
 12267	                            )),
 12268	                    )
 12269	            } else {
 12270	                more.size(px(sb::RAIL_BUTTON))
 12271	            });
 12272	            if self.sidebar_state.more_open {
 12273	                let entries: Vec<SidebarMenuEntry<'_>> = self
 12274	                    .sidebar_panels
 12275	                    .iter()
 12276	                    .filter(|panel| panel.id != sidebar_shell::FIXED_PANEL_ID)
 12277	                    .map(|panel| SidebarMenuEntry {
 12278	                        id: panel.id.as_str(),
 12279	                        label: panel.label.as_str(),
 12280	                        pinned: self.sidebar_state.pins.is_pinned(&panel.id),
 12281	                        active: self
 12282	                            .sidebar_state
 12283	                            .active_panel_id
 12284	                            .as_ref()
 12285	                            .is_some_and(|active| active == &panel.id),
 12286	                    })
 12287	                    .collect();
 12288	                let entry_focus = self.sidebar_more_focus.entries.clone();
 12289	                let focus_lookup = move |id: &str| {
 12290	                    entry_focus
 12291	                        .get(id)
 12292	                        .expect("sidebar More menu entry focus handle")
 12293	                        .clone()
 12294	                };
 12295	                let focus_handles = EntryMenuFocusHandles {
 12296	                    entries: &focus_lookup,
 12297	                    browse: self.sidebar_more_focus.browse.clone(),
 12298	                    create: self.sidebar_more_focus.create.clone(),
 12299	                };
 12300	                let menu_dispatch = self.sidebar_dispatch.clone();
 12301	                let menu_action: entry_customization::MenuAction =
 12302	                    Rc::new(move |_, action, window, cx| {
 12303	                        // EntryMenuContent's contract is dismiss-before-act for
 12304	                        // every row, including pin and footer actions.
 12305	                        menu_dispatch(SidebarAction::DismissMoreMenu, window, cx);
 12306	                        match action {
 12307	                            entry_customization::Action::Open(id) => menu_dispatch(
 12308	                                SidebarAction::SelectPanelMore(id.to_owned()),
 12309	                                window,
 12310	                                cx,
 12311	                            ),
 12312	                            entry_customization::Action::Pin(id) => menu_dispatch(
 12313	                                SidebarAction::SetPinned {
 12314	                                    id: id.to_owned(),
 12315	                                    pinned: true,
 12316	                                },
 12317	                                window,
 12318	                                cx,
 12319	                            ),
 12320	                            entry_customization::Action::Browse => {
 12321	                                menu_dispatch(SidebarAction::BrowsePlugins, window, cx)
 12322	                            }
 12323	                            entry_customization::Action::Create => {
 12324	                                menu_dispatch(SidebarAction::CreatePlugin, window, cx)
 12325	                            }
 12326	                        }
 12327	                    });
 12328	                let panel_icons: HashMap<String, &'static str> = self
 12329	                    .sidebar_panels
 12330	                    .iter()
 12331	                    .map(|panel| (panel.id.clone(), panel.icon_glyph))
 12332	                    .collect();
 12333	                let entry_icon = move |request: EntryIconRequest<'_>| {
 12334	                    let panel_icon = panel_icons
 12335	                        .get(request.id)
 12336	                        .copied()
 12337	                        .unwrap_or("personalization-outline");
 12338	                    icon(panel_icon)
 12339	                        .size(request.size as f32)
 12340	                        .color(if request.active {
 12341	                            p.alias_brand_primary
 12342	                        } else {
 12343	                            p.alias_label_secondary
 12344	                        })
 12345	                        .into_any_element()
 12346	                };
 12347	                let content = entry_customization::menu_content_with_focus(
 12348	                    EntryRegion::Sidebar,
 12349	                    &entries,
 12350	                    self.sidebar_panels
 12351	                        .iter()
 12352	                        .any(|panel| panel.id == sidebar_shell::FIXED_PANEL_ID),
 12353	                    cx.global::<Catalog>().locale(),
 12354	                    &entry_icon,
 12355	                    menu_action,
 12356	                    true,
 12357	                    &focus_handles,
 12358	                    window,
 12359	                    cx,
 12360	                );
 12361	
 12362	                let mut focus_walk: Vec<(FocusHandle, SidebarAction)> = Vec::new();
 12363	                for entry in entries.iter().filter(|entry| !entry.pinned) {
 12364	                    if let Some(handles) = self.sidebar_more_focus.entries.get(entry.id) {
 12365	                        focus_walk.push((
 12366	                            handles.row.clone(),
 12367	                            SidebarAction::SelectPanelMore(entry.id.to_owned()),
 12368	                        ));
 12369	                        focus_walk.push((
 12370	                            handles.pin.clone(),
 12371	                            SidebarAction::SetPinned {
 12372	                                id: entry.id.to_owned(),
 12373	                                pinned: true,
 12374	                            },
 12375	                        ));
 12376	                    }
 12377	                }
 12378	                if self
 12379	                    .sidebar_panels
 12380	                    .iter()
 12381	                    .any(|panel| panel.id == sidebar_shell::FIXED_PANEL_ID)
 12382	                {
 12383	                    focus_walk.push((
 12384	                        self.sidebar_more_focus.browse.clone(),
 12385	                        SidebarAction::BrowsePlugins,
 12386	                    ));
 12387	                }
 12388	                focus_walk.push((
 12389	                    self.sidebar_more_focus.create.clone(),
 12390	                    SidebarAction::CreatePlugin,
 12391	                ));
 12392	                if !focus_walk.iter().any(|(focus, _)| focus.is_focused(window))
 12393	                    && let Some((focus, _)) = focus_walk.first()
 12394	                {
 12395	                    window.focus(focus);
 12396	                }
 12397	
 12398	                let menu_max_width = (f32::from(window.viewport_size().width) - 24.0).max(0.0);
 12399	                let outside_dispatch = self.sidebar_dispatch.clone();
 12400	                let key_dispatch = self.sidebar_dispatch.clone();
 12401	                let anchor_focus = self.sidebar_more_focus.anchor.clone();
 12402	                let key_anchor_focus = anchor_focus.clone();
 12403	                let mut panel = div()
 12404	                    .id("sidebar-more-menu")
 12405	                    .flex()
 12406	                    .flex_col()
 12407	                    .w(px(288.0))
 12408	                    .max_w(px(menu_max_width))
 12409	                    .gap(px(2.0))
 12410	                    .p(px(4.0))
 12411	                    .rounded(px(radius::MD))
 12412	                    .bg(p.alias_bg_layer_2)
 12413	                    .border(px(0.5))
 12414	                    .border_color(p.alias_border_l2)
 12415	                    .on_mouse_down_out(move |_, window, cx| {
 12416	                        outside_dispatch(SidebarAction::DismissMoreMenu, window, cx);
 12417	                    })
 12418	                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
 12419	                        let key = event.keystroke.key.as_str();
 12420	                        if key == "escape" || (key == "tab" && event.keystroke.modifiers.shift) {
 12421	                            cx.stop_propagation();
 12422	                            key_dispatch(SidebarAction::DismissMoreMenu, window, cx);
 12423	                            window.focus(&key_anchor_focus);
 12424	                            return;
 12425	                        }
 12426	                        let focused = focus_walk
 12427	                            .iter()
 12428	                            .position(|(focus, _)| focus.is_focused(window));
 12429	                        if matches!(key, "down" | "up" | "home" | "end") {
 12430	                            cx.stop_propagation();
 12431	                            let next = match key {
 12432	                                "home" => 0,
 12433	                                "end" => focus_walk.len().saturating_sub(1),
 12434	                                "down" => focused.map_or(0, |index| (index + 1) % focus_walk.len()),
 12435	                                _ => focused.map_or(0, |index| {
 12436	                                    if index == 0 {
 12437	                                        focus_walk.len() - 1
 12438	                                    } else {
 12439	                                        index - 1
 12440	                                    }
 12441	                                }),
 12442	                            };
 12443	                            if let Some((focus, _)) = focus_walk.get(next) {
 12444	                                window.focus(focus);
 12445	                            }
 12446	                            return;
 12447	                        }
 12448	                        if key == "tab" {
 12449	                            cx.stop_propagation();
 12450	                            if let Some((_, action)) =
 12451	                                focused.and_then(|index| focus_walk.get(index))
 12452	                            {
 12453	                                key_dispatch(SidebarAction::DismissMoreMenu, window, cx);
 12454	                                key_dispatch(action.clone(), window, cx);
 12455	                            } else if let Some((focus, _)) = focus_walk.first() {
 12456	                                window.focus(focus);
 12457	                            }
 12458	                        }
 12459	                    })
 12460	                    .child(content);
 12461	                let menu_x = if wide {
 12462	                    self.sidebar_state.width + 8.0
 12463	                } else {
 12464	                    layout::SIDEBAR_COLLAPSED + 8.0
 12465	                };
 12466	                let row_height = if wide { 36.0 } else { 38.0 };
 12467	                let menu_y =
 12468	                    if wide { 126.0 } else { 88.0 } + pinned_panel_count as f32 * row_height;
 12469	                list = list.child(deferred(
 12470	                    anchored()
 12471	                        .position(point(px(menu_x), px(menu_y)))
 12472	                        .snap_to_window_with_margin(px(12.0))
 12473	                        .child(panel),
 12474	                ));
 12475	            }
 12476	        }
 12477	        list
 12478	    }
 12479	
 12480	    fn footer_connection_indicator(
 12481	        &self,
 12482	        cx: &App,
 12483	    ) -> Option<dsh_client_ui_primitives::units::u131a::render::ConnectionIndicatorLabels> {
 12484	        let locale = cx.global::<Catalog>().locale();
 12485	        Some(
 12486	            dsh_client_ui_primitives::units::u131a::render::ConnectionIndicatorLabels {
 12487	                disconnected: settings_shell::copy(locale, "connection.error"),
 12488	                connecting: settings_shell::copy(locale, "connection.connecting"),
 12489	                recovered: settings_shell::copy(locale, "connection.connected"),
 12490	                reconnect_action: settings_shell::copy(locale, "connection.reconnect"),
 12491	                restart_action: settings_shell::copy(locale, "connection.restart"),
 12492	            },
 12493	        )
 12494	    }
 12495	
 12496	    fn settings_trigger(&self, wide: bool, cx: &App) -> Div {
 12497	        // Backend/session reachability is not the same fact as a settings
 12498	        // read failure. Once the typed Host client is installed the shell is
 12499	        // connected; settings errors stay inside the Settings surface.
 12500	        let connected = self.runtime.read(cx).session_client.is_some();
 12501	        let indicator = if connected {
 12502	            None
 12503	        } else {
 12504	            self.connection_indicator
 12505	        };
 12506	        settings_shell::render_trigger(
 12507	            wide,
 12508	            self.settings_state.open,
 12509	            &self.settings_shortcut(),
 12510	            indicator,
 12511	            &self.settings_desktop_update,
 12512	            &self.settings_trigger_focus,
 12513	            cx.global::<Catalog>().locale(),
 12514	            &self.settings_dispatch,
 12515	            cx,
 12516	        )
 12517	    }
 12518	
 12519	    fn sidebar(
 12520	        &self,
 12521	        width: f32,
 12522	        drawer: bool,
 12523	        window: &mut Window,
 12524	        cx: &mut Context<Self>,
 12525	    ) -> impl IntoElement {
 12526	        let theme = cx.theme();
 12527	        let p = theme.palette;
 12528	        let platform = theme.platform;
 12529	        let wide = self.sidebar_open;
 12530	        let mut root = div()
 12531	            .relative()
 12532	            .flex()
 12533	            .flex_col()
 12534	            .flex_none()
 12535	            .h_full()
 12536	            .w(px(width))
 12537	            .overflow_hidden();
 12538	        root = if platform.has_vibrancy() && !drawer {
 12539	            root.bg(p.specific_sidebar_tint)
 12540	                .child(div().absolute().inset_0().bg(linear_gradient(
 12541	                    180.0,
 12542	                    linear_color_stop(p.specific_sidebar_wash_top, 0.0),
 12543	                    linear_color_stop(p.specific_sidebar_wash_bottom, 1.0),
 12544	                )))
 12545	        } else {
 12546	            root.bg(p.specific_sidebar_fill)
 12547	        };
 12548	        if !drawer && !platform.has_vibrancy() {
 12549	            root = root.border_r(px(0.5)).border_color(p.alias_border_l1);
 12550	        }
 12551	        let navigation = cx.t(ns::SIDEBAR, "navigation.label");
 12552	        let workspace_notice = self.workspace_notice.clone().map(|message| {
 12553	            div()
 12554	                .mx(px(sb::ROW_PADDING - sb::PAINT_INSET))
 12555	                .mb(px(6.0))
 12556	                .px(px(8.0))
 12557	                .py(px(5.0))
 12558	                .rounded(px(radius::SM))
 12559	                .bg(p.specific_input_major)
 12560	                .text_size(px(11.0))
 12561	                .line_height(px(16.0))
 12562	                .text_color(p.alias_state_warn_label)
 12563	                .child(truncated(SharedString::from(message)))
 12564	        });
 12565	        let content = if wide {
 12566	            let mut column = div()
 12567	                .relative()
 12568	                .flex()
 12569	                .flex_col()
 12570	                .size_full()
 12571	                .py(px(sb::BLOCK_PADDING))
 12572	                .px(px(sb::INLINE_PADDING))
 12573	                .text_size(px(sb::FONT_SIZE))
 12574	                .text_color(p.alias_label_primary);
 12575	            if platform == Platform::MacOs {
 12576	                column = column.child(
 12577	                    div()
 12578	                        .flex()
 12579	                        .flex_none()
 12580	                        .items_center()
 12581	                        .justify_end()
 12582	                        .h(px(sb::TOP_STRIP_HEIGHT))
 12583	                        .mt(px(-sb::BLOCK_PADDING))
 12584	                        .mx(px(-sb::INLINE_PADDING))
 12585	                        .px(px(sb::INLINE_PADDING + sb::PAINT_INSET))
 12586	                        .window_drag_region()
 12587	                        .child(self.sidebar_toggle(true, cx)),
 12588	                );
 12589	            }
 12590	            let mut logo_row = div()
 12591	                .flex()
 12592	                .flex_none()
 12593	                .items_center()
 12594	                .justify_end()
 12595	                .gap(px(sb::LOGO_ROW_GAP))
 12596	                .h(px(sb::LOGO_ROW_HEIGHT))
 12597	                .pt(px(8.0))
 12598	                .pb(px(8.0))
 12599	                .pl(px(8.0))
 12600	                .window_drag_region()
 12601	                .child(self.brand(cx));
 12602	            if platform == Platform::MacOs {
 12603	                logo_row = logo_row.mt(px(-sb::TOP_STRIP_LOGO_OVERLAP));
 12604	            } else {
 12605	                logo_row = logo_row.child(self.sidebar_toggle(true, cx));
 12606	            }
 12607	            column
 12608	                .child(logo_row)
 12609	                .child(
 12610	                    div()
 12611	                        .flex()
 12612	                        .flex_none()
 12613	                        .items_center()
 12614	                        .gap(px(sb::LABEL_GAP))
 12615	                        .mx(px(sb::PAINT_INSET + 1.0))
 12616	                        .mb(px(6.0))
 12617	                        .child(self.new_session_button(true, cx)),
 12618	                )
 12619	                .child(
 12620	                    div()
 12621	                        .flex()
 12622	                        .flex_col()
 12623	                        .flex_1()
 12624	                        .min_h_0()
 12625	                        .px(px(sb::PAINT_INSET))
 12626	                        .child(self.panel_navigation(true, window, cx))
 12627	                        .child(
 12628	                            div()
 12629	                                .flex()
 12630	                                .flex_col()
 12631	                                .flex_1()
 12632	                                .min_h_0()
 12633	                                .w(px((width - 22.0).max(0.0)))
 12634	                                .when_some(workspace_notice, |column, notice| column.child(notice))
 12635	                                .child(self.workspace_browser.clone()),
 12636	                        ),
 12637	                )
 12638	                .child(self.account_ui.read(cx).render_notices())
 12639	                .child({
 12640	                    let connected = self.runtime.read(cx).session_client.is_some();
 12641	                    let indicator = if connected {
 12642	                        None
 12643	                    } else {
 12644	                        self.connection_indicator
 12645	                    };
 12646	                    let installing = self
 12647	                        .settings_desktop_update
 12648	                        .presentation
 12649	                        .as_ref()
 12650	                        .is_some_and(|state| state.phase == DesktopUpdatePhase::Installing);
 12651	                    let locale = cx.global::<Catalog>().locale();
 12652	                    let account_shortcut = self.settings_shortcut().keys;
 12653	                    let mut footer = div().flex().flex_none().items_center().gap(px(4.0)).child(
 12654	                        div().flex().flex_1().min_w_0().child(
 12655	                            self.account_ui.update(cx, |ui, cx| {
 12656	                                ui.set_shell(
 12657	                                    locale,
 12658	                                    true,
 12659	                                    (!account_shortcut.is_empty())
 12660	                                        .then_some(account_shortcut.clone()),
 12661	                                    false,
 12662	                                    cx,
 12663	                                );
 12664	                                ui.render_menu(window, cx)
 12665	                            }),
 12666	                        ),
 12667	                    );
 12668	                    if !installing {
 12669	                        if let Some(state) = indicator {
 12670	                            use dsh_client_ui_primitives::units::u131a::behavior::ConnectionIndicatorState as PrimitiveConnectionState;
 12671	                            let primitive_state = match state {
 12672	                                ConnectionIndicatorState::Connecting => PrimitiveConnectionState::Connecting,
 12673	                                ConnectionIndicatorState::Disconnected => PrimitiveConnectionState::Disconnected,
 12674	                                ConnectionIndicatorState::Recovered => PrimitiveConnectionState::Recovered,
 12675	                            };
 12676	                            let dispatch = self.settings_dispatch.clone();
 12677	                            let reconnect: dsh_client_ui_primitives::units::u131a::render::UiAction =
 12678	                                Rc::new(move |window, cx| {
 12679	                                    dispatch(settings_shell::Gesture::Reconnect, window, cx);
 12680	                                });
 12681	                            if let Some(labels) = self.footer_connection_indicator(cx) {
 12682	                                footer = footer.child(
 12683	                                    dsh_client_ui_primitives::units::u131a::render::connection_indicator(
 12684	                                        primitive_state,
 12685	                                        &labels,
 12686	                                        false,
 12687	                                        reconnect,
 12688	                                        cx,
 12689	                                    ),
 12690	                                );
 12691	                            }
 12692	                        }
 12693	                    }
 12694	                    let desktop_hidden = indicator.is_some() && !installing;
 12695	                    if let Some(update) = desktop_shell::views::render_desktop_update_indicator(
 12696	                        true,
 12697	                        desktop_hidden,
 12698	                        &self.settings_desktop_update,
 12699	                        locale,
 12700	                        &self.settings_dispatch,
 12701	                        cx,
 12702	                    ) {
 12703	                        footer = footer.child(update);
 12704	                    }
 12705	                    footer
 12706	                })
 12707	        } else {
 12708	            div()
 12709	                .flex()
 12710	                .flex_col()
 12711	                .items_center()
 12712	                .size_full()
 12713	                .gap(px(sb::RAIL_GAP))
 12714	                .pt(px(sb::RAIL_PADDING_TOP
 12715	                    + if platform == Platform::MacOs {
 12716	                        sb::TOP_STRIP_HEIGHT - sb::RAIL_PADDING_TOP
 12717	                    } else {
 12718	                        0.0
 12719	                    }))
 12720	                .px(px(sb::RAIL_PADDING_X))
 12721	                .pb(px(sb::RAIL_PADDING_BOTTOM))
 12722	                .window_drag_region()
 12723	                .child(self.sidebar_toggle(false, cx))
 12724	                .child(self.new_session_button(false, cx))
 12725	                .child(self.panel_navigation(false, window, cx))
 12726	                .child(div().flex_1())
 12727	                .child(self.account_ui.read(cx).render_notices())
 12728	                .child({
 12729	                    let locale = cx.global::<Catalog>().locale();
 12730	                    let account_shortcut = self.settings_shortcut().keys;
 12731	                    self.account_ui.update(cx, |ui, cx| {
 12732	                        ui.set_shell(
 12733	                            locale,
 12734	                            false,
 12735	                            (!account_shortcut.is_empty()).then_some(account_shortcut.clone()),
 12736	                            false,
 12737	                            cx,
 12738	                        );
 12739	                        ui.render_menu(window, cx)
 12740	                    })
 12741	                })
 12742	        };
 12743	        root.child(content)
 12744	    }
 12745	
 12746	    /// Complete right-dock surface: simultaneous docked panes, the oracle's
 12747	    /// zero-layout-room split divider, and floating panes layered above it.
 12748	    fn terminal_sidebar(
 12749	        &mut self,
 12750	        width: f32,
 12751	        height: f32,
 12752	        window: &mut Window,
 12753	        cx: &mut Context<Self>,
 12754	    ) -> impl IntoElement {
 12755	        let layout = self.terminal_sidebar.layout.clone();
 12756	        let ratio = clamp_split_ratio(layout.split_ratio);
 12757	        let has_secondary = layout.secondary.is_some();
 12758	        let primary_width = if has_secondary {
 12759	            (width * ratio).max(1.0)
 12760	        } else {
 12761	            width
 12762	        };
 12763	        let secondary_width = if has_secondary {
 12764	            (width - primary_width).max(1.0)
 12765	        } else {
 12766	            0.0
 12767	        };
 12768	        let chrome_in_primary = !has_secondary;
 12769	        let viewport_width = f32::from(window.viewport_size().width);
 12770	        let viewport_height = f32::from(window.viewport_size().height);
 12771	        let surface_left = viewport_width - width;
 12772	        let p = cx.theme().palette;
 12773	        let mut surface = div()
 12774	            .id("right-dock-surface")
 12775	            .relative()
 12776	            .flex()
 12777	            .flex_none()
 12778	            .w(px(width))
 12779	            .h_full()
 12780	            .text_color(p.alias_label_primary);
 12781	        let primary = self.terminal_pane(
 12782	            &layout.primary.id,
 12783	            primary_width,
 12784	            height,
 12785	            chrome_in_primary,
 12786	            false,
 12787	            window,
 12788	            cx,
 12789	        );
 12790	        let mut docked = div().flex().flex_row().flex_1().min_w_0().h_full().child(
 12791	            div()
 12792	                .flex_none()
 12793	                .w(px(primary_width))
 12794	                .h_full()
 12795	                .child(primary),
 12796	        );
 12797	        if let Some(secondary) = layout.secondary.clone() {
 12798	            let drag_width = width;
 12799	            let divider_hit = div()
 12800	                .id("right-dock-split-divider-hit")
 12801	                .absolute()
 12802	                .left(px(-4.0))
 12803	                .top_0()
 12804	                .bottom_0()
 12805	                .w(px(8.0))
 12806	                .cursor(CursorStyle::ResizeLeftRight)
 12807	                .on_mouse_down(
 12808	                    MouseButton::Left,
 12809	                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
 12810	                        this.right_split_drag = Some((
 12811	                            f32::from(event.position.x),
 12812	                            this.terminal_sidebar.layout.split_ratio,
 12813	                        ));
 12814	                        let _ = drag_width;
 12815	                        cx.stop_propagation();
 12816	                    }),
 12817	                );
 12818	            docked = docked
 12819	                .child(
 12820	                    div()
 12821	                        .id("right-dock-split-divider")
 12822	                        .relative()
 12823	                        .flex_none()
 12824	                        .w(px(0.0))
 12825	                        .h_full()
 12826	                        .child(
 12827	                            div()
 12828	                                .absolute()
 12829	                                .left(px(-0.25))
 12830	                                .top_0()
 12831	                                .bottom_0()
 12832	                                .w(px(0.5))
 12833	                                .bg(p.alias_border_l4),
 12834	                        )
 12835	                        .child(divider_hit),
 12836	                )
 12837	                .child(div().flex_none().w(px(secondary_width)).h_full().child(
 12838	                    self.terminal_pane(
 12839	                        &secondary.id,
 12840	                        secondary_width,
 12841	                        height,
 12842	                        true,
 12843	                        false,
 12844	                        window,
 12845	                        cx,
 12846	                    ),
 12847	                ));
 12848	        }
 12849	        surface = surface.child(docked);
 12850	
 12851	        let mut floating: Vec<_> = layout.floating.values().cloned().collect();
 12852	        floating.sort_by_key(|pane| pane.z);
 12853	        for pane in floating {
 12854	            let raw_x = pane.x.unwrap_or(72.0);
 12855	            let raw_y = pane.y.unwrap_or(72.0);
 12856	            let pane_width = pane.width.max(220.0);
 12857	            let pane_height = pane.height.unwrap_or(300.0).max(140.0);
 12858	            let (clamped_x, clamped_y) = clamp_floating_position(
 12859	                raw_x,
 12860	                raw_y,
 12861	                pane_width,
 12862	                pane_height,
 12863	                viewport_width,
 12864	                viewport_height,
 12865	            );
 12866	            let local_x = clamped_x - surface_left;
 12867	            let pane_id = pane.id.clone();
 12868	            let move_state = RightFloatDrag {
 12869	                pane_id: pane_id.clone(),
 12870	                origin_x: 0.0,
 12871	                origin_y: 0.0,
 12872	                x: clamped_x,
 12873	                y: clamped_y,
 12874	                width: pane_width,
 12875	                height: pane_height,
 12876	                resize: false,
 12877	            };
 12878	            let resize_state = RightFloatDrag {
 12879	                resize: true,
 12880	                ..move_state.clone()
 12881	            };
 12882	            let dock_pane_id = pane_id.clone();
 12883	            let close_pane_id = pane_id.clone();
 12884	            let raise_pane_id = pane_id.clone();
 12885	            let body =
 12886	                self.terminal_pane(&pane.id, pane_width, pane_height, false, true, window, cx);
 12887	            surface = surface.child(
 12888	                div()
 12889	                    .id(SharedString::from(format!("right-float-{pane_id}")))
 12890	                    .absolute()
 12891	                    .left(px(local_x))
 12892	                    .top(px(clamped_y))
 12893	                    .w(px(pane_width))
 12894	                    .h(px(pane_height))
 12895	                    .flex()
 12896	                    .flex_col()
 12897	                    .overflow_hidden()
 12898	                    .rounded(px(radius::LG))
 12899	                    .border(px(0.5))
 12900	                    .border_color(p.alias_border_l2)
 12901	                    .bg(p.alias_bg_layer_2)
 12902	                    .shadow_lg()
 12903	                    .on_mouse_down(
 12904	                        MouseButton::Left,
 12905	                        cx.listener(move |this, _, _, cx| {
 12906	                            let _ = this.terminal_sidebar.raise_floating(&raise_pane_id);
 12907	                            cx.notify();
 12908	                        }),
 12909	                    )
 12910	                    .child(
 12911	                        div()
 12912	                            .id(SharedString::from(format!("right-float-grip-{pane_id}")))
 12913	                            .absolute()
 12914	                            .top_0()
 12915	                            .left_0()
 12916	                            .right_0()
 12917	                            .h(px(38.0))
 12918	                            .cursor(CursorStyle::OpenHand)
 12919	                            .on_mouse_down(
 12920	                                MouseButton::Left,
 12921	                                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
 12922	                                    let mut drag = move_state.clone();
 12923	                                    drag.origin_x = f32::from(event.position.x);
 12924	                                    drag.origin_y = f32::from(event.position.y);
 12925	                                    this.right_float_drag = Some(drag);
 12926	                                    cx.stop_propagation();
 12927	                                }),
 12928	                            ),
 12929	                    )
 12930	                    .child(body)
 12931	                    .child(
 12932	                        div()
 12933	                            .id(SharedString::from(format!("right-float-dock-{pane_id}")))
 12934	                            .absolute()
 12935	                            .top(px(14.0))
 12936	                            .right(px(34.0))
 12937	                            .size(px(28.0))
 12938	                            .flex()
 12939	                            .items_center()
 12940	                            .justify_center()
 12941	                            .rounded(px(6.0))
 12942	                            .cursor_pointer()
 12943	                            .text_color(p.alias_label_secondary)
 12944	                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 12945	                            .on_click(cx.listener(move |this, _, _, cx| {
 12946	                                let _ = this.terminal_sidebar.dock(&dock_pane_id);
 12947	                                cx.stop_propagation();
 12948	                                cx.notify();
 12949	                            }))
 12950	                            .child(icon("panel-left-outline").size(15.0)),
 12951	                    )
 12952	                    .child(
 12953	                        div()
 12954	                            .id(SharedString::from(format!("right-float-close-{pane_id}")))
 12955	                            .absolute()
 12956	                            .top(px(14.0))
 12957	                            .right(px(6.0))
 12958	                            .size(px(28.0))
 12959	                            .flex()
 12960	                            .items_center()
 12961	                            .justify_center()
 12962	                            .rounded(px(6.0))
 12963	                            .cursor_pointer()
 12964	                            .text_color(p.alias_label_secondary)
 12965	                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 12966	                            .on_click(cx.listener(move |this, _, _, cx| {
 12967	                                if let Some(pane) =
 12968	                                    this.terminal_sidebar.layout.floating.get(&close_pane_id)
 12969	                                    && let Some(active) = pane.active.clone()
 12970	                                {
 12971	                                    this.close_terminal_tab(&active);
 12972	                                }
 12973	                                cx.stop_propagation();
 12974	                                cx.notify();
 12975	                            }))
 12976	                            .child(icon("close-outline").size(15.0)),
 12977	                    )
 12978	                    .child(
 12979	                        div()
 12980	                            .id(SharedString::from(format!("right-float-resize-{pane_id}")))
 12981	                            .absolute()
 12982	                            .right_0()
 12983	                            .bottom_0()
 12984	                            .size(px(20.0))
 12985	                            .cursor(CursorStyle::ResizeUpRightDownLeft)
 12986	                            .on_mouse_down(
 12987	                                MouseButton::Left,
 12988	                                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
 12989	                                    let mut drag = resize_state.clone();
 12990	                                    drag.origin_x = f32::from(event.position.x);
 12991	                                    drag.origin_y = f32::from(event.position.y);
 12992	                                    this.right_float_drag = Some(drag);
 12993	                                    cx.stop_propagation();
 12994	                                }),
 12995	                            )
 12996	                            .child(
 12997	                                div()
 12998	                                    .absolute()
 12999	                                    .right(px(4.0))
 13000	                                    .bottom(px(4.0))
 13001	                                    .w(px(8.0))
 13002	                                    .h(px(8.0))
 13003	                                    .border_r(px(1.5))
 13004	                                    .border_b(px(1.5))
 13005	                                    .border_color(p.alias_label_caption)
 13006	                                    .rounded_br(px(4.0))
 13007	                                    .opacity(0.75),
 13008	                            ),
 13009	                    ),
 13010	            );
 13011	        }
 13012	        surface
 13013	    }
 13014	
 13015	    fn terminal_pane(
 13016	        &mut self,
 13017	        pane_id: &str,
 13018	        width: f32,
 13019	        height: f32,
 13020	        chrome: bool,
 13021	        floating: bool,
 13022	        window: &mut Window,
 13023	        cx: &mut Context<Self>,
 13024	    ) -> gpui::AnyElement {
 13025	        let pane = self
 13026	            .right_pane(pane_id)
 13027	            .unwrap_or_else(|| SidebarPaneState::new(pane_id, SidebarPaneKind::Primary));
 13028	        let (platform, p) = {
 13029	            let theme = cx.theme();
 13030	            (theme.platform, theme.palette)
 13031	        };
 13032	        let title = terminal_copy(cx, "title", &[]);
 13033	        let new_label = terminal_copy(cx, "new", &[]);
 13034	        let active_tab = self.right_tab_in_pane(&pane);
 13035	        let active_tab_key = active_tab.as_ref().map(occurrence_key);
 13036	        let active_tab_kind = active_tab.as_ref().map(|tab| tab.id.clone());
 13037	        if active_tab_kind.as_deref() != Some("files") {
 13038	            self.files_navigator
 13039	                .update(cx, |view, _| view.set_fill_width(false));
 13040	        }
 13041	        let body_height = (height - 38.0).max(80.0);
 13042	        let terminal_size = self.theme_snapshot.font_sizes.get(FontRole::Terminal) as f32;
 13043	        let terminal_scale = terminal_size / 13.0;
 13044	        let terminal_cell_width = 7.8 * terminal_scale;
 13045	        let terminal_line_height = 18.0 * terminal_scale;
 13046	        let terminal_family = Self::configured_family(
 13047	            self.theme_snapshot.font_families.get(FontRole::Terminal),
 13048	            "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
 13049	        );
 13050	        let active = active_tab_key
 13051	            .as_deref()
 13052	            .and_then(|key| self.terminal_for_key(key))
 13053	            .map(|(key, view)| {
 13054	                let session = self.terminal_sidebar.session_id.clone();
 13055	                let host_state = view.state.get_snapshot();
 13056	                let cache_key = (session.clone(), key.clone());
 13057	                let scroll = self
 13058	                    .terminal_scrolls
 13059	                    .entry((session, key.clone()))
 13060	                    .or_insert_with(ScrollHandle::new)
 13061	                    .clone();
 13062	                let scroll_top = -f32::from(scroll.offset().y);
 13063	                let scroll_bottom = f32::from(scroll.max_offset().height);
 13064	                let presentation = self.terminal_presentations.entry(cache_key).or_default();
 13065	                presentation.mount(&view);
 13066	                presentation.observe_scroll(scroll_top, scroll_bottom);
 13067	                presentation.apply_render(view.as_ref(), &host_state);
 13068	                let projected = presentation.view_state(&host_state);
 13069	                if projected.writable
 13070	                    && let Some((cols, rows)) = fit_grid(
 13071	                        width - 16.0,
 13072	                        body_height,
 13073	                        terminal_cell_width,
 13074	                        terminal_line_height,
 13075	                        projected.max_cols,
 13076	                        projected.max_rows,
 13077	                    )
 13078	                    && (projected.cols != cols || projected.rows != rows)
 13079	                    && presentation.resize_pending() != Some((cols as usize, rows as usize))
 13080	                {
 13081	                    presentation.resize_host(cols as usize, rows as usize);
 13082	                    view.resize(cols as usize, rows as usize);
 13083	                }
 13084	                let projected = presentation.view_state(&host_state);
 13085	                let cursor = (
 13086	                    projected.styled_screen.cursor_row,
 13087	                    projected.styled_screen.cursor_col,
 13088	                    projected.styled_screen.cursor_hidden,
 13089	                );
 13090	                let follow = presentation.follows_scroll_bottom();
 13091	                (key, view, projected, cursor, scroll, follow)
 13092	            });
 13093	        if let Some((_, _, _, _, scroll, true)) = active.as_ref() {
 13094	            scroll.scroll_to_bottom();
 13095	        }
 13096	
 13097	        let mut strip = div()
 13098	            .flex()
 13099	            .flex_none()
 13100	            .items_center()
 13101	            .h(px(38.0))
 13102	            .pt(px(10.0))
 13103	            .pl(px(10.0))
 13104	            .pr(px(6.0))
 13105	            .gap(px(4.0))
 13106	            .overflow_hidden();
 13107	        let strip_scroll = self
 13108	            .right_strip_scrolls
 13109	            .entry(pane_id.to_owned())
 13110	            .or_insert_with(ScrollHandle::new)
 13111	            .clone();
 13112	        let mut chips = div()
 13113	            .id(SharedString::from(format!("right-strip-tabs-{pane_id}")))
 13114	            .flex()
 13115	            .items_center()
 13116	            .min_w_0()
 13117	            .overflow_x_scroll()
 13118	            .track_scroll(&strip_scroll);
 13119	        let docked_tab_count = self.terminal_sidebar.layout.primary.tabs.len()
 13120	            + self
 13121	                .terminal_sidebar
 13122	                .layout
 13123	                .secondary
 13124	                .as_ref()
 13125	                .map_or(0, |pane| pane.tabs.len());
 13126	        for tab in pane.tabs.clone() {
 13127	            let key = occurrence_key(&tab);
 13128	            let active_key = pane.active.as_deref() == Some(key.as_str());
 13129	            let view_key = (self.terminal_sidebar.session_id.clone(), key.clone());
 13130	            let host_info = self
 13131	                .terminal_views
 13132	                .get(&view_key)
 13133	                .and_then(|view| view.state.get_snapshot().info);
 13134	            let terminal_title = if tab.guide {
 13135	                sidebar_copy(cx, "tab.guide.title", &[]).to_string()
 13136	            } else {
 13137	                host_info
 13138	                    .as_ref()
 13139	                    .map(|info| info.title.clone())
 13140	                    .or(tab.title.clone())
 13141	                    .unwrap_or_else(|| title.to_string())
 13142	            };
 13143	            let agent_controlled = host_info.as_ref().is_some_and(|info| {
 13144	                info.origin == HostTerminalParty::Agent && info.control == HostTerminalParty::Agent
 13145	            });
 13146	            let sandbox_badge = !agent_controlled
 13147	                && host_info.as_ref().is_some_and(|info| {
 13148	                    matches!(
 13149	                        info.sandbox_mode,
 13150	                        Some(HostSandboxMode::ReadOnly | HostSandboxMode::WorkspaceWrite)
 13151	                    )
 13152	                });
 13153	            let renameable_terminal = tab.id == "terminal" || tab.page == "terminal";
 13154	            let editing_title = self
 13155	                .terminal_rename
 13156	                .as_ref()
 13157	                .filter(|(rename_key, _, _)| rename_key == &key)
 13158	                .map(|(_, _, draft)| draft.clone());
 13159	            let select_key = key.clone();
 13160	            let close_key = key.clone();
 13161	            let menu_key = key.clone();
 13162	            let hide_close = tab.guide && !floating && docked_tab_count == 1;
 13163	            let drag_key = key.clone();
 13164	            let drag_pane_id = pane.id.clone();
 13165	            chips = chips.child(
 13166	                div()
 13167	                    .id(SharedString::from(format!("terminal-tab-{key}")))
 13168	                    .flex()
 13169	                    .items_center()
 13170	                    .gap(px(5.0))
 13171	                    .h(px(28.0))
 13172	                    .px(px(10.0))
 13173	                    .min_w(px(80.0))
 13174	                    .max_w(px(170.0))
 13175	                    .rounded(px(6.0))
 13176	                    .cursor_pointer()
 13177	                    .when(active_key, |this| this.bg(p.alias_markdown_tag))
 13178	                    .text_color(if active_key {
 13179	                        p.alias_label_primary
 13180	                    } else {
 13181	                        p.alias_label_secondary
 13182	                    })
 13183	                    .when(
 13184	                        self.right_tab_drag
 13185	                            .as_ref()
 13186	                            .is_some_and(|drag| drag.key == key),
 13187	                        |this| this.opacity(0.4),
 13188	                    )
 13189	                    .on_mouse_down(
 13190	                        MouseButton::Left,
 13191	                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
 13192	                            if renameable_terminal && event.click_count >= 2 {
 13193	                                this.begin_terminal_rename(&drag_key, window, cx);
 13194	                                cx.stop_propagation();
 13195	                                return;
 13196	                            }
 13197	                            this.right_tab_drag = Some(RightTabDrag {
 13198	                                key: drag_key.clone(),
 13199	                                pane_id: drag_pane_id.clone(),
 13200	                                origin_x: f32::from(event.position.x),
 13201	                                origin_y: f32::from(event.position.y),
 13202	                                x: f32::from(event.position.x),
 13203	                                y: f32::from(event.position.y),
 13204	                            });
 13205	                            cx.notify();
 13206	                        }),
 13207	                    )
 13208	                    .on_mouse_down(
 13209	                        MouseButton::Right,
 13210	                        cx.listener(move |this, _, _, cx| {
 13211	                            this.right_tab_menu = Some(menu_key.clone());
 13212	                            cx.stop_propagation();
 13213	                            cx.notify();
 13214	                        }),
 13215	                    )
 13216	                    .on_click(cx.listener(move |this, _, window, cx| {
 13217	                        this.right_tab_menu = None;
 13218	                        this.select_terminal_tab(&select_key);
 13219	                        window.focus(&this.terminal_focus);
 13220	                        cx.notify();
 13221	                    }))
 13222	                    .child(match tab.id.as_str() {
 13223	                        "guide" => inline_svg_current_color(
 13224	                            GUIDE_COMPASS_SVG,
 13225	                            16.0,
 13226	                            p.alias_label_tertiary,
 13227	                        )
 13228	                        .into_any_element(),
 13229	                        "files" => inline_svg(GUIDE_FILES_ARTWORK_SVG, 16.0).into_any_element(),
 13230	                        "browser" => inline_svg(GUIDE_BROWSER_ARTWORK_SVG, 16.0).into_any_element(),
 13231	                        _ => icon("api-outline").size(16.0).into_any_element(),
 13232	                    })
 13233	                    .when(agent_controlled, |this| {
 13234	                        this.child(
 13235	                            div()
 13236	                                .flex_none()
 13237	                                .px(px(3.0))
 13238	                                .rounded(px(3.0))
 13239	                                .text_size(px(9.0))
 13240	                                .bg(p.alias_state_business_tertiary)
 13241	                                .text_color(p.alias_state_business_primary)
 13242	                                .child(terminal_copy(cx, "badge.agent", &[])),
 13243	                        )
 13244	                    })
 13245	                    .when(sandbox_badge, |this| {
 13246	                        this.child(
 13247	                            div()
 13248	                                .flex_none()
 13249	                                .px(px(3.0))
 13250	                                .rounded(px(3.0))
 13251	                                .text_size(px(9.0))
 13252	                                .bg(p.alias_state_warn_tertiary)
 13253	                                .text_color(p.alias_state_warn_primary)
 13254	                                .child(terminal_copy(cx, "badge.sandbox", &[])),
 13255	                        )
 13256	                    })
 13257	                    .child(
 13258	                        div()
 13259	                            .flex_1()
 13260	                            .min_w_0()
 13261	                            .overflow_hidden()
 13262	                            .when_some(editing_title.clone(), |container, draft| {
 13263	                                container.child(
 13264	                                    div()
 13265	                                        .w(px(120.0))
 13266	                                        .min_w(px(48.0))
 13267	                                        .max_w_full()
 13268	                                        .px(px(4.0))
 13269	                                        .bg(p.alias_bg_layer_1)
 13270	                                        .border(px(0.5))
 13271	                                        .border_color(p.alias_border_l3)
 13272	                                        .rounded(px(radius::SM))
 13273	                                        .track_focus(&self.terminal_rename_focus)
 13274	                                        .on_key_down(cx.listener(Self::terminal_rename_key))
 13275	                                        .on_mouse_down(
 13276	                                            MouseButton::Left,
 13277	                                            cx.listener(|_, _, _, cx| cx.stop_propagation()),
 13278	                                        )
 13279	                                        .on_mouse_down_out(cx.listener(|this, _, window, cx| {
 13280	                                            this.commit_terminal_rename(window, cx);
 13281	                                        }))
 13282	                                        .child(SharedString::from(draft)),
 13283	                                )
 13284	                            })
 13285	                            .when(editing_title.is_none(), |container| {
 13286	                                container.child(truncated(terminal_title))
 13287	                            }),
 13288	                    )
 13289	                    .when(!hide_close, |this| {
 13290	                        this.child(
 13291	                            div()
 13292	                                .id(SharedString::from(format!("terminal-close-{close_key}")))
 13293	                                .flex()
 13294	                                .items_center()
 13295	                                .justify_center()
 13296	                                .size(px(20.0))
 13297	                                .rounded(px(6.0))
 13298	                                .cursor_pointer()
 13299	                                .hover(move |style| style.bg(p.alias_button_tool_bar_hover))
 13300	                                .on_click(cx.listener(move |this, _, _, cx| {
 13301	                                    this.close_terminal_tab(&close_key);
 13302	                                    cx.stop_propagation();
 13303	                                    cx.notify();
 13304	                                }))
 13305	                                .child(icon("close-outline").size(14.0)),
 13306	                        )
 13307	                    }),
 13308	            );
 13309	        }
 13310	        strip = strip.child(chips);
 13311	        strip = strip.child(
 13312	            div()
 13313	                .id("terminal-new-tab")
 13314	                .flex()
 13315	                .items_center()
 13316	                .justify_center()
 13317	                .size(px(28.0))
 13318	                .rounded(px(6.0))
 13319	                .cursor_pointer()
 13320	                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 13321	                .tooltip({
 13322	                    let label = new_label.clone();
 13323	                    move |_, cx| cx.new(|_| Tooltip(label.clone())).into()
 13324	                })
 13325	                .on_click(cx.listener(|this, _, _, cx| {
 13326	                    this.terminal_sidebar.open_guide();
 13327	                    cx.notify();
 13328	                }))
 13329	                .child(icon("plus-outline").size(15.0).color(p.alias_label_primary)),
 13330	        );
 13331	        strip = strip.child(div().flex_1().min_w_0());
 13332	        if !floating && let Some(split_key) = pane.active.clone() {
 13333	            strip = strip.child(
 13334	                div()
 13335	                    .id("terminal-split-pane")
 13336	                    .flex()
 13337	                    .items_center()
 13338	                    .justify_center()
 13339	                    .size(px(28.0))
 13340	                    .rounded(px(6.0))
 13341	                    .cursor_pointer()
 13342	                    .text_color(p.alias_label_secondary)
 13343	                    .when(self.terminal_sidebar.layout.secondary.is_some(), |this| {
 13344	                        this.opacity(0.4)
 13345	                    })
 13346	                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 13347	                    .on_click(cx.listener(move |this, _, _, cx| {
 13348	                        if this.terminal_sidebar.layout.secondary.is_none() {
 13349	                            let _ = this.terminal_sidebar.split(&split_key);
 13350	                        }
 13351	                        cx.notify();
 13352	                    }))
 13353	                    .child(icon("compare-split-outline").size(15.0)),
 13354	            );
 13355	        }
 13356	        let fullscreen = self.terminal_sidebar.layout.fullscreen;
 13357	        if chrome {
 13358	            strip = strip.child(
 13359	                div()
 13360	                    .id("terminal-toggle-fullscreen")
 13361	                    .flex()
 13362	                    .items_center()
 13363	                    .justify_center()
 13364	                    .size(px(28.0))
 13365	                    .rounded(px(6.0))
 13366	                    .cursor_pointer()
 13367	                    .text_color(p.alias_label_secondary)
 13368	                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 13369	                    .on_click(cx.listener(|this, _, _, cx| {
 13370	                        this.terminal_sidebar.toggle_fullscreen();
 13371	                        cx.notify();
 13372	                    }))
 13373	                    .child(
 13374	                        icon(if fullscreen {
 13375	                            "sidebar-right-exit-fullscreen"
 13376	                        } else {
 13377	                            "sidebar-right-fullscreen"
 13378	                        })
 13379	                        .size(15.0),
 13380	                    ),
 13381	            );
 13382	            strip = strip.child(
 13383	                div()
 13384	                    .id("terminal-sidebar-collapse")
 13385	                    .flex()
 13386	                    .items_center()
 13387	                    .justify_center()
 13388	                    .size(px(28.0))
 13389	                    .rounded(px(6.0))
 13390	                    .cursor_pointer()
 13391	                    .text_color(p.alias_label_secondary)
 13392	                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 13393	                    .on_click(cx.listener(|this, _, window, cx| {
 13394	                        this.toggle_terminal(&ToggleTerminal, window, cx)
 13395	                    }))
 13396	                    .child(icon("panel-left-outline").size(15.0)),
 13397	            );
 13398	        }
 13399	
 13400	        let mut body = div()
 13401	            .flex()
 13402	            .flex_col()
 13403	            .flex_1()
 13404	            .min_h_0()
 13405	            .pt(px(8.0))
 13406	            .bg(p.alias_bg_base);
 13407	        if let Some((
 13408	            _key,
 13409	            view,
 13410	            state,
 13411	            (cursor_row, cursor_col, cursor_hidden),
 13412	            terminal_scroll,
 13413	            _,
 13414	        )) = active
 13415	        {
 13416	            let status = terminal_status(&state);
 13417	            let ended = matches!(
 13418	                status,
 13419	                Some(TerminalStatus::Exited(_)) | Some(TerminalStatus::Closed)
 13420	            );
 13421	            let retry = !ended
 13422	                && matches!(
 13423	                    state.phase,
 13424	                    TerminalPhase::Failed | TerminalPhase::Disconnected
 13425	                );
 13426	            let readonly = state.phase == TerminalPhase::Connected
 13427	                && state.process_state == Some(TerminalProcessState::Running)
 13428	                && !state.writable;
 13429	            if status.is_some() || retry || readonly {
 13430	                let mut row = div()
 13431	                    .flex()
 13432	                    .flex_none()
 13433	                    .flex_wrap()
 13434	                    .items_center()
 13435	                    .min_h(px(28.0))
 13436	                    .px(px(12.0))
 13437	                    .py(px(5.0))
 13438	                    .gap(px(8.0))
 13439	                    .bg(p.alias_bg_layer_2)
 13440	                    .text_size(px(13.0))
 13441	                    .text_color(p.alias_label_primary);
 13442	                if let Some(status) = status {
 13443	                    let code = state
 13444	                        .exit_code
 13445	                        .map_or_else(|| "—".into(), |code| code.to_string());
 13446	                    let text = if matches!(status, TerminalStatus::Exited(_)) {
 13447	                        terminal_copy(cx, status_locale_key(&status), &[("code", &code)])
 13448	                    } else {
 13449	                        terminal_copy(cx, status_locale_key(&status), &[])
 13450	                    };
 13451	                    row = row.child(text);
 13452	                }
 13453	                if readonly {
 13454	                    let control_view = view.clone();
 13455	                    row = row.child(terminal_copy(cx, "readonly", &[])).child(
 13456	                        div()
 13457	                            .id("terminal-take-control")
 13458	                            .px(px(8.0))
 13459	                            .h(px(22.0))
 13460	                            .flex()
 13461	                            .items_center()
 13462	                            .rounded(px(5.0))
 13463	                            .cursor_pointer()
 13464	                            .bg(p.alias_button_tool_bar_fill)
 13465	                            .text_color(p.alias_label_primary)
 13466	                            .hover(move |style| style.bg(p.alias_button_tool_bar_hover))
 13467	                            .on_click(cx.listener(move |_, _, _, cx| {
 13468	                                control_view.connect();
 13469	                                cx.notify();
 13470	                            }))
 13471	                            .child(terminal_copy(cx, "control", &[])),
 13472	                    );
 13473	                }
 13474	                if retry {
 13475	                    let reconnect_view = view.clone();
 13476	                    let refresh_view = view.clone();
 13477	                    let runtime = self.runtime_handle.clone();
 13478	                    let has_info = state.process_state.is_some();
 13479	                    row = row.child(
 13480	                        div()
 13481	                            .id("terminal-reconnect")
 13482	                            .px(px(8.0))
 13483	                            .h(px(22.0))
 13484	                            .flex()
 13485	                            .items_center()
 13486	                            .rounded(px(5.0))
 13487	                            .cursor_pointer()
 13488	                            .bg(p.alias_button_tool_bar_fill)
 13489	                            .text_color(p.alias_label_primary)
 13490	                            .hover(move |style| style.bg(p.alias_button_tool_bar_hover))
 13491	                            .on_click(cx.listener(move |_, _, _, cx| {
 13492	                                if has_info {
 13493	                                    reconnect_view.connect();
 13494	                                } else {
 13495	                                    let refresh_view = refresh_view.clone();
 13496	                                    runtime.spawn(async move {
 13497	                                        let _ = refresh_view.refresh().await;
 13498	                                    });
 13499	                                }
 13500	                                cx.notify();
 13501	                            }))
 13502	                            .child(terminal_copy(
 13503	                                cx,
 13504	                                if state.phase == TerminalPhase::Disconnected {
 13505	                                    "reconnect"
 13506	                                } else {
 13507	                                    "retry"
 13508	                                },
 13509	                                &[],
 13510	                            )),
 13511	                    );
 13512	                }
 13513	                if ended {
 13514	                    row = row.child(
 13515	                        div()
 13516	                            .id("terminal-new-ended")
 13517	                            .px(px(8.0))
 13518	                            .h(px(22.0))
 13519	                            .flex()
 13520	                            .items_center()
 13521	                            .rounded(px(5.0))
 13522	                            .cursor_pointer()
 13523	                            .bg(p.alias_button_tool_bar_fill)
 13524	                            .text_color(p.alias_label_primary)
 13525	                            .hover(move |style| style.bg(p.alias_button_tool_bar_hover))
 13526	                            .on_click(cx.listener(|this, _, window, cx| {
 13527	                                this.open_terminal(None, window, cx)
 13528	                            }))
 13529	                            .child(new_label.clone()),
 13530	                    );
 13531	                }
 13532	                body = body.child(row);
 13533	            }
 13534	            const ROW_HEIGHT: f32 = 18.0;
 13535	            const OVERSCAN_ROWS: usize = 4;
 13536	            let rows = terminal_visible_rows(&state.styled_screen);
 13537	            let row_count = rows.len();
 13538	            let total_rows = row_count.max(1);
 13539	            let scroll_top = (-f32::from(terminal_scroll.offset().y)).max(0.0);
 13540	            let viewport_height = f32::from(terminal_scroll.bounds().size.height).max(ROW_HEIGHT);
 13541	            let (first, last) = terminal_row_window(
 13542	                row_count,
 13543	                scroll_top,
 13544	                viewport_height,
 13545	                ROW_HEIGHT,
 13546	                OVERSCAN_ROWS,
 13547	            );
 13548	            let trailing_rows = total_rows.saturating_sub(last);
 13549	            let cursor_screen_y = cursor_row as f32 * terminal_line_height - scroll_top;
 13550	            let cursor_visible = cursor_screen_y >= 0.0 && cursor_screen_y <= viewport_height;
 13551	            let focused = self.terminal_focus.is_focused(window);
 13552	            let (cursor_fill, _) =
 13553	                terminal_cursor_colors(&state.theme, p.alias_label_primary, p.alias_bg_layer_1);
 13554	            let mut screen_rows = div()
 13555	                .relative()
 13556	                .flex()
 13557	                .flex_col()
 13558	                .min_w_0()
 13559	                .h(px(total_rows as f32 * ROW_HEIGHT))
 13560	                .child(div().flex_none().h(px(first as f32 * ROW_HEIGHT)))
 13561	                .children(rows[first..last].iter().map(|row| {
 13562	                    div()
 13563	                        .h(px(ROW_HEIGHT))
 13564	                        .whitespace_nowrap()
 13565	                        .child(terminal_row_styled_text(
 13566	                            row,
 13567	                            &state.theme,
 13568	                            p.alias_label_primary,
 13569	                            p.alias_bg_base,
 13570	                        ))
 13571	                        .into_any_element()
 13572	                }))
 13573	                .child(div().flex_none().h(px(trailing_rows as f32 * ROW_HEIGHT)));
 13574	            if focused
 13575	                && state.process_state == Some(TerminalProcessState::Running)
 13576	                && !cursor_hidden
 13577	            {
 13578	                screen_rows = screen_rows.child(
 13579	                    div()
 13580	                        .absolute()
 13581	                        .left(px(cursor_col as f32 * 7.8))
 13582	                        .top(px(cursor_row as f32 * ROW_HEIGHT))
 13583	                        .w(px(8.0))
 13584	                        .h(px(ROW_HEIGHT - 1.0))
 13585	                        .rounded(px(1.0))
 13586	                        .bg(cursor_fill)
 13587	                        .opacity(0.75),
 13588	                );
 13589	            }
 13590	            body = body.child(
 13591	                div()
 13592	                    .id("terminal-screen")
 13593	                    .flex()
 13594	                    .flex_col()
 13595	                    .flex_1()
 13596	                    .min_h_0()
 13597	                    .overflow_hidden()
 13598	                    .p(px(8.0))
 13599	                    .bg(p.alias_bg_base)
 13600	                    .text_color(if focused {
 13601	                        p.alias_label_primary
 13602	                    } else {
 13603	                        p.alias_label_secondary
 13604	                    })
 13605	                    .font_family(terminal_family.clone())
 13606	                    .text_size(px(terminal_size))
 13607	                    .line_height(px(terminal_line_height))
 13608	                    .track_focus(&self.terminal_focus)
 13609	                    .focus_ring(cx)
 13610	                    .on_key_down(cx.listener(Self::terminal_key))
 13611	                    .on_mouse_down(
 13612	                        MouseButton::Left,
 13613	                        cx.listener(|this, _, window, cx| {
 13614	                            window.focus(&this.terminal_focus);
 13615	                            cx.notify();
 13616	                        }),
 13617	                    )
 13618	                    .relative()
 13619	                    .when(
 13620	                        focused
 13621	                            && state.process_state == Some(TerminalProcessState::Running)
 13622	                            && !cursor_hidden
 13623	                            && cursor_visible,
 13624	                        |this| {
 13625	                            this.child(
 13626	                                div()
 13627	                                    .absolute()
 13628	                                    .left(px(8.0 + cursor_col as f32 * terminal_cell_width))
 13629	                                    .top(px(8.0 + cursor_screen_y))
 13630	                                    .w(px(terminal_cell_width.max(4.0)))
 13631	                                    .h(px((terminal_line_height - 1.0).max(4.0)))
 13632	                                    .rounded(px(1.0))
 13633	                                    .bg(p.alias_state_business_primary)
 13634	                                    .opacity(0.75),
 13635	                            )
 13636	                        },
 13637	                    )
 13638	                    .child(scroll_area(
 13639	                        "terminal-scroll",
 13640	                        &terminal_scroll,
 13641	                        Elevation::L1,
 13642	                        screen_rows,
 13643	                        cx,
 13644	                    )),
 13645	            );
 13646	            let issue_error = state
 13647	                .issue
 13648	                .map(|issue| terminal_copy(cx, issue.locale_key(), &[]).to_string());
 13649	            if let Some(error) = issue_error.or(state.error).or(self.terminal_error.clone()) {
 13650	                body = body.child(
 13651	                    div()
 13652	                        .flex_none()
 13653	                        .px(px(12.0))
 13654	                        .py(px(10.0))
 13655	                        .bg(p.alias_bg_layer_2)
 13656	                        .text_size(px(13.0))
 13657	                        .text_color(p.alias_label_primary)
 13658	                        .child(terminal_copy(cx, "failed", &[("message", &error)])),
 13659	                );
 13660	            }
 13661	        } else if active_tab_kind.as_deref() == Some("files") {
 13662	            self.files_navigator
 13663	                .update(cx, |view, _| view.set_fill_width(true));
 13664	            let root_path = self
 13665	                .workspace
 13666	                .as_ref()
 13667	                .map(|workspace| workspace.root().display().to_string())
 13668	                .unwrap_or_default();
 13669	            let search_open = self
 13670	                .files_navigator
 13671	                .read(cx)
 13672	                .controller
 13673	                .state()
 13674	                .search_visible;
 13675	            let mut header = div()
 13676	                .flex()
 13677	                .flex_none()
 13678	                .items_center()
 13679	                .gap(px(4.0))
 13680	                .h(px(38.0))
 13681	                .pl(px(16.0))
 13682	                .pr(px(6.0))
 13683	                .border_b(px(0.5))
 13684	                .border_color(p.alias_border_l3)
 13685	                .text_size(px(13.0))
 13686	                .child(
 13687	                    div()
 13688	                        .flex_1()
 13689	                        .min_w_0()
 13690	                        .mr(px(12.0))
 13691	                        .overflow_hidden()
 13692	                        .whitespace_nowrap()
 13693	                        .text_color(p.alias_label_primary)
 13694	                        .child(truncated(root_path)),
 13695	                )
 13696	                .child(
 13697	                    div()
 13698	                        .id("files-page-reload")
 13699	                        .size(px(28.0))
 13700	                        .flex()
 13701	                        .items_center()
 13702	                        .justify_center()
 13703	                        .rounded(px(6.0))
 13704	                        .cursor_pointer()
 13705	                        .text_color(p.alias_label_secondary)
 13706	                        .hover(move |style| {
 13707	                            style
 13708	                                .bg(p.alias_interactive_bg_hover)
 13709	                                .text_color(p.alias_label_primary)
 13710	                        })
 13711	                        .on_click(cx.listener(|this, _, _, cx| {
 13712	                            cx.stop_propagation();
 13713	                            this.refresh_workspace(cx);
 13714	                        }))
 13715	                        .child(icon("refresh-outline").size(15.0)),
 13716	                )
 13717	                .child(
 13718	                    div()
 13719	                        .id("files-page-search-toggle")
 13720	                        .size(px(28.0))
 13721	                        .flex()
 13722	                        .items_center()
 13723	                        .justify_center()
 13724	                        .rounded(px(6.0))
 13725	                        .cursor_pointer()
 13726	                        .text_color(if search_open {
 13727	                            p.alias_label_primary
 13728	                        } else {
 13729	                            p.alias_label_secondary
 13730	                        })
 13731	                        .when(search_open, |this| this.bg(p.alias_interactive_bg_active))
 13732	                        .hover(move |style| {
 13733	                            style
 13734	                                .bg(p.alias_interactive_bg_hover)
 13735	                                .text_color(p.alias_label_primary)
 13736	                        })
 13737	                        .on_click(cx.listener(|this, _, _, cx| {
 13738	                            cx.stop_propagation();
 13739	                            this.files_navigator.update(cx, |view, cx| {
 13740	                                view.toggle_search();
 13741	                                cx.notify();
 13742	                            });
 13743	                        }))
 13744	                        .child(icon("search-outline").size(15.0)),
 13745	                );
 13746	            let mut files_body = div()
 13747	                .flex()
 13748	                .flex_col()
 13749	                .flex_1()
 13750	                .min_h_0()
 13751	                .min_w_0()
 13752	                .overflow_hidden()
 13753	                .bg(p.alias_bg_base)
 13754	                .child(header);
 13755	            if let Some(error) = self.workspace_error.clone() {
 13756	                files_body = files_body.child(
 13757	                    div()
 13758	                        .px(px(12.0))
 13759	                        .py(px(5.0))
 13760	                        .bg(p.alias_bg_layer_2)
 13761	                        .text_color(p.alias_label_primary)
 13762	                        .child(error),
 13763	                );
 13764	            }
 13765	            body = body.child(
 13766	                files_body.child(
 13767	                    div()
 13768	                        .flex()
 13769	                        .flex_1()
 13770	                        .min_h_0()
 13771	                        .min_w_0()
 13772	                        .child(self.files_navigator.clone()),
 13773	                ),
 13774	            );
 13775	        } else if active_tab_kind.as_deref() == Some("browser") {
 13776	            if let Some(key) = active_tab_key.clone() {
 13777	                let browser = self.ensure_browser_view(&key, cx);
 13778	                body = body.child(browser);
 13779	            } else {
 13780	                body = body.child(
 13781	                    div()
 13782	                        .p(px(12.0))
 13783	                        .text_color(p.alias_label_tertiary)
 13784	                        .child(sidebar_copy(cx, "tab.unavailable", &[])),
 13785	                );
 13786	            }
 13787	        } else {
 13788	            let description = terminal_copy(cx, "description", &[]);
 13789	            let terminal_entry_title = terminal_copy(cx, "new", &[]);
 13790	            let mut guide = div()
 13791	                .flex()
 13792	                .flex_col()
 13793	                .flex_1()
 13794	                .items_center()
 13795	                .justify_center()
 13796	                .gap(px(14.0))
 13797	                .px(px(24.0))
 13798	                .py(px(14.0))
 13799	                .id("terminal-guide-scroll")
 13800	                .overflow_y_scroll()
 13801	                .child(
 13802	                    div()
 13803	                        .flex_none()
 13804	                        .w(px(56.0))
 13805	                        .h(px(56.0))
 13806	                        .mb(px(16.0))
 13807	                        .text_color(p.specific_guide_hero)
 13808	                        .child(inline_svg_current_color(
 13809	                            GUIDE_COMPASS_SVG,
 13810	                            56.0,
 13811	                            p.specific_guide_hero,
 13812	                        )),
 13813	                );
 13814	
 13815	            let trigger = div()
 13816	                .id("terminal-shell-menu-trigger")
 13817	                .flex_none()
 13818	                .w(px(20.0))
 13819	                .h(px(20.0))
 13820	                .items_center()
 13821	                .justify_center()
 13822	                .rounded(px(4.0))
 13823	                .cursor_pointer()
 13824	                .hover(|style| style.bg(p.alias_interactive_bg_hover))
 13825	                .on_click(cx.listener(|this, _, _, cx| {
 13826	                    cx.stop_propagation();
 13827	                    if this.terminal_shell_menu_open {
 13828	                        this.close_terminal_shell_menu();
 13829	                    } else {
 13830	                        this.terminal_shell_menu_open = true;
 13831	                        this.request_terminal_shells(cx);
 13832	                    }
 13833	                    cx.notify();
 13834	                }))
 13835	                .child(
 13836	                    icon("chevron-down-outline")
 13837	                        .size(14.0)
 13838	                        .color(p.alias_label_tertiary),
 13839	                );
 13840	            let mut shell_anchor = div().relative().flex_none().child(trigger);
 13841	            if self.terminal_shell_menu_open {
 13842	                let mut menu = div()
 13843	                    .flex()
 13844	                    .flex_col()
 13845	                    .min_w(px(144.0))
 13846	                    .max_w(px(360.0))
 13847	                    .p(px(4.0))
 13848	                    .rounded(px(radius::LG))
 13849	                    .bg(p.specific_menu)
 13850	                    .shadow_lg();
 13851	                if let Some(error) = self.terminal_error.clone() {
 13852	                    menu = menu
 13853	                        .child(
 13854	                            div()
 13855	                                .flex()
 13856	                                .items_center()
 13857	                                .h(px(34.0))
 13858	                                .px(px(8.0))
 13859	                                .rounded(px(radius::MD))
 13860	                                .text_size(px(13.0))
 13861	                                .line_height(px(20.0))
 13862	                                .text_color(p.alias_label_primary)
 13863	                                .opacity(0.4)
 13864	                                .child(div().flex_1().min_w_0().child(truncated(terminal_copy(
 13865	                                    cx,
 13866	                                    "failed",
 13867	                                    &[("message", &error)],
 13868	                                )))),
 13869	                        )
 13870	                        .child(
 13871	                            div()
 13872	                                .id("terminal-shell-retry")
 13873	                                .flex()
 13874	                                .items_center()
 13875	                                .h(px(34.0))
 13876	                                .px(px(8.0))
 13877	                                .rounded(px(radius::MD))
 13878	                                .cursor_pointer()
 13879	                                .text_size(px(13.0))
 13880	                                .line_height(px(20.0))
 13881	                                .hover(|style| style.bg(p.alias_interactive_bg_hover))
 13882	                                .on_click(cx.listener(|this, _, _, cx| {
 13883	                                    cx.stop_propagation();
 13884	                                    this.request_terminal_shells(cx);
 13885	                                    cx.notify();
 13886	                                }))
 13887	                                .child(terminal_copy(cx, "retry", &[])),
 13888	                        );
 13889	                } else if self.terminal_shells_requested {
 13890	                    menu = menu.child(
 13891	                        div()
 13892	                            .flex()
 13893	                            .items_center()
 13894	                            .h(px(34.0))
 13895	                            .px(px(8.0))
 13896	                            .rounded(px(radius::MD))
 13897	                            .text_size(px(13.0))
 13898	                            .line_height(px(20.0))
 13899	                            .text_color(p.alias_label_tertiary)
 13900	                            .opacity(0.4)
 13901	                            .child(terminal_copy(cx, "shellLoading", &[])),
 13902	                    );
 13903	                } else if self.terminal_shells.is_empty() {
 13904	                    menu = menu.child(
 13905	                        div()
 13906	                            .flex()
 13907	                            .items_center()
 13908	                            .h(px(34.0))
 13909	                            .px(px(8.0))
 13910	                            .rounded(px(radius::MD))
 13911	                            .text_size(px(13.0))
 13912	                            .line_height(px(20.0))
 13913	                            .text_color(p.alias_label_tertiary)
 13914	                            .opacity(0.4)
 13915	                            .child(terminal_copy(cx, "shellEmpty", &[])),
 13916	                    );
 13917	                } else {
 13918	                    for shell in self.terminal_shells.clone() {
 13919	                        let path = shell.path.clone();
 13920	                        let selected =
 13921	                            self.terminal_selected_shell.as_deref() == Some(shell.path.as_str());
 13922	                        menu = menu.child(
 13923	                            div()
 13924	                                .id(SharedString::from(format!("terminal-shell-{}", shell.name)))
 13925	                                .flex()
 13926	                                .items_center()
 13927	                                .gap(px(6.0))
 13928	                                .h(px(34.0))
 13929	                                .px(px(8.0))
 13930	                                .rounded(px(radius::MD))
 13931	                                .cursor_pointer()
 13932	                                .text_size(px(13.0))
 13933	                                .line_height(px(20.0))
 13934	                                .text_color(p.alias_label_primary)
 13935	                                .hover(|style| style.bg(p.alias_interactive_bg_hover))
 13936	                                .on_click(cx.listener(move |this, _, window, cx| {
 13937	                                    cx.stop_propagation();
 13938	                                    this.terminal_selected_shell = Some(path.clone());
 13939	                                    this.close_terminal_shell_menu();
 13940	                                    this.open_terminal(Some(path.clone()), window, cx);
 13941	                                }))
 13942	                                .child(div().flex_1().min_w_0().child(truncated(shell.name)))
 13943	                                .child(div().flex_none().size(px(14.0)).when(selected, |this| {
 13944	                                    this.child(icon("check-outline").size(14.0))
 13945	                                })),
 13946	                        );
 13947	                    }
 13948	                }
 13949	                shell_anchor = shell_anchor.child(gpui::deferred(
 13950	                    div()
 13951	                        .id("terminal-shell-menu")
 13952	                        .absolute()
 13953	                        .top(relative(1.0))
 13954	                        .right_0()
 13955	                        .mt(px(4.0))
 13956	                        .child(menu)
 13957	                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
 13958	                            this.close_terminal_shell_menu();
 13959	                            cx.notify();
 13960	                        })),
 13961	                ));
 13962	            }
 13963	            let title_row = div()
 13964	                .flex()
 13965	                .items_center()
 13966	                .min_w_0()
 13967	                .gap(px(4.0))
 13968	                .child(
 13969	                    div()
 13970	                        .flex_1()
 13971	                        .min_w_0()
 13972	                        .overflow_hidden()
 13973	                        .text_size(px(14.0))
 13974	                        .line_height(px(19.6))
 13975	                        .text_color(p.alias_label_primary)
 13976	                        .truncate()
 13977	                        .child(terminal_entry_title.clone()),
 13978	                )
 13979	                .child(shell_anchor);
 13980	
 13981	            let card_text = div()
 13982	                .flex()
 13983	                .flex_col()
 13984	                .flex_1()
 13985	                .min_w_0()
 13986	                .gap(px(3.0))
 13987	                .child(title_row)
 13988	                .child(
 13989	                    div()
 13990	                        .text_size(px(11.0))
 13991	                        .line_height(px(15.4))
 13992	                        .text_color(p.alias_label_tertiary)
 13993	                        .truncate()
 13994	                        .child(description),
 13995	                );
 13996	            let shortcut_modifier = if platform == Platform::MacOs {
 13997	                "⌃"
 13998	            } else {
 13999	                "Ctrl"
 14000	            };
 14001	            let files_shortcut_keys: Vec<&str> = if platform == Platform::MacOs {
 14002	                vec!["⌥", "⌘", "P"]
 14003	            } else {
 14004	                vec!["Ctrl", "Alt", "P"]
 14005	            };
 14006	            if !self
 14007	                .right_unpinned_guide_entries
 14008	                .contains("files:workspace")
 14009	            {
 14010	                guide = guide.child(
 14011	                    div()
 14012	                        .id("guide-entry-files-workspace")
 14013	                        .flex()
 14014	                        .items_center()
 14015	                        .gap(px(14.0))
 14016	                        .w(px(380.0))
 14017	                        .max_w_full()
 14018	                        .min_h(px(56.0))
 14019	                        .px(px(20.0))
 14020	                        .py(px(14.0))
 14021	                        .overflow_hidden()
 14022	                        .rounded(px(radius::XL))
 14023	                        .border(px(0.5))
 14024	                        .border_color(p.alias_border_l3)
 14025	                        .bg(p.alias_bg_layer_1)
 14026	                        .cursor_pointer()
 14027	                        .hover(|style| style.bg(p.alias_interactive_bg_hover))
 14028	                        .on_click(cx.listener(|this, _, _, cx| {
 14029	                            this.open_files_page();
 14030	                            cx.notify();
 14031	                        }))
 14032	                        .child(
 14033	                            div()
 14034	                                .flex_none()
 14035	                                .w(px(26.0))
 14036	                                .h(px(26.0))
 14037	                                .items_center()
 14038	                                .justify_center()
 14039	                                .child(inline_svg(GUIDE_FILES_ARTWORK_SVG, 26.0)),
 14040	                        )
 14041	                        .child(
 14042	                            div()
 14043	                                .flex()
 14044	                                .flex_col()
 14045	                                .flex_1()
 14046	                                .min_w_0()
 14047	                                .gap(px(3.0))
 14048	                                .child(
 14049	                                    div()
 14050	                                        .text_size(px(14.0))
 14051	                                        .line_height(px(19.6))
 14052	                                        .text_color(p.alias_label_primary)
 14053	                                        .truncate()
 14054	                                        .child(files_copy(cx, "guide.title", &[])),
 14055	                                )
 14056	                                .child(
 14057	                                    div()
 14058	                                        .text_size(px(11.0))
 14059	                                        .line_height(px(15.4))
 14060	                                        .text_color(p.alias_label_tertiary)
 14061	                                        .truncate()
 14062	                                        .child(files_copy(cx, "guide.description", &[])),
 14063	                                ),
 14064	                        )
 14065	                        .child(render_shortcut_keys(&files_shortcut_keys, false, cx)),
 14066	                );
 14067	            }
 14068	            guide = guide.child(
 14069	                div()
 14070	                    .id("terminal-guide-entry")
 14071	                    .flex()
 14072	                    .items_center()
 14073	                    .gap(px(14.0))
 14074	                    .w(px(380.0))
 14075	                    .max_w_full()
 14076	                    .min_h(px(56.0))
 14077	                    .px(px(20.0))
 14078	                    .py(px(14.0))
 14079	                    .overflow_hidden()
 14080	                    .rounded(px(radius::XL))
 14081	                    .border(px(0.5))
 14082	                    .border_color(p.alias_border_l3)
 14083	                    .bg(p.alias_bg_layer_1)
 14084	                    .cursor_pointer()
 14085	                    .hover(|style| style.bg(p.alias_interactive_bg_hover))
 14086	                    .on_click(cx.listener(|this, _, window, cx| {
 14087	                        this.open_terminal(None, window, cx);
 14088	                    }))
 14089	                    .child(
 14090	                        div()
 14091	                            .flex_none()
 14092	                            .w(px(26.0))
 14093	                            .h(px(26.0))
 14094	                            .items_center()
 14095	                            .justify_center()
 14096	                            .child(inline_svg(TERMINAL_ARTWORK_SVG, 26.0)),
 14097	                    )
 14098	                    .child(card_text)
 14099	                    .child(render_shortcut_keys(&[shortcut_modifier, "`"], false, cx)),
 14100	            );
 14101	            let mut more_card = div()
 14102	                .id("guide-entry-more-tools")
 14103	                .relative()
 14104	                .flex()
 14105	                .items_center()
 14106	                .gap(px(14.0))
 14107	                .w(px(380.0))
 14108	                .max_w_full()
 14109	                .min_h(px(56.0))
 14110	                .px(px(20.0))
 14111	                .py(px(14.0))
 14112	                .overflow_hidden()
 14113	                .rounded(px(radius::XL))
 14114	                .border(px(0.5))
 14115	                .border_color(p.alias_border_l3)
 14116	                .bg(if self.right_more_menu_open {
 14117	                    p.alias_interactive_bg_hover
 14118	                } else {
 14119	                    p.alias_bg_layer_1
 14120	                })
 14121	                .cursor_pointer()
 14122	                .hover(|style| style.bg(p.alias_interactive_bg_hover))
 14123	                .on_click(cx.listener(|this, _, _, cx| {
 14124	                    cx.stop_propagation();
 14125	                    this.right_more_menu_open = !this.right_more_menu_open;
 14126	                    cx.notify();
 14127	                }))
 14128	                .child(
 14129	                    div()
 14130	                        .flex_none()
 14131	                        .w(px(26.0))
 14132	                        .h(px(26.0))
 14133	                        .items_center()
 14134	                        .justify_center()
 14135	                        .child(inline_svg(GUIDE_MORE_ARTWORK_SVG, 22.0)),
 14136	                )
 14137	                .child(
 14138	                    div()
 14139	                        .flex()
 14140	                        .flex_col()
 14141	                        .flex_1()
 14142	                        .min_w_0()
 14143	                        .gap(px(3.0))
 14144	                        .child(
 14145	                            div()
 14146	                                .text_size(px(14.0))
 14147	                                .line_height(px(19.6))
 14148	                                .text_color(p.alias_label_primary)
 14149	                                .truncate()
 14150	                                .child(sidebar_copy(cx, "tab.guide.more", &[])),
 14151	                        ),
 14152	                );
 14153	            if self.right_more_menu_open {
 14154	                let menu_entries: [SidebarMenuEntry<'_>; 0] = [];
 14155	                let shell = cx.entity();
 14156	                let menu_action: entry_customization::MenuAction =
 14157	                    Rc::new(move |_, action, window, cx| {
 14158	                        let _ = shell.update(cx, |this, cx| {
 14159	                            this.right_more_menu_open = false;
 14160	                            match action {
 14161	                                entry_customization::Action::Open(id) => {
 14162	                                    if id.starts_with("terminal:") {
 14163	                                        this.open_terminal(None, window, cx);
 14164	                                    } else if id.starts_with("browser:") {
 14165	                                        this.open_browser_page();
 14166	                                    }
 14167	                                }
 14168	                                entry_customization::Action::Pin(id) => {
 14169	                                    this.right_unpinned_guide_entries.remove(id);
 14170	                                }
 14171	                                entry_customization::Action::Browse => {
 14172	                                    this.sidebar_state
 14173	                                        .select_panel(sidebar_shell::FIXED_PANEL_ID);
 14174	                                }
 14175	                                entry_customization::Action::Create => {
 14176	                                    this.start_rightbar_creator_draft(cx);
 14177	                                }
 14178	                            }
 14179	                            cx.notify();
 14180	                        });
 14181	                    });
 14182	                let secondary_ink = p.alias_label_secondary;
 14183	                let entry_icon = move |request: EntryIconRequest<'_>| {
 14184	                    icon("plugin-pinwheel-outline")
 14185	                        .size(request.size as f32)
 14186	                        .color(secondary_ink)
 14187	                        .into_any_element()
 14188	                };
 14189	                let content = entry_customization::menu_content(
 14190	                    EntryRegion::Rightbar,
 14191	                    &menu_entries,
 14192	                    true,
 14193	                    cx.global::<Catalog>().locale(),
 14194	                    &entry_icon,
 14195	                    menu_action,
 14196	                    cx,
 14197	                );
 14198	                more_card = more_card.child(gpui::deferred(
 14199	                    div()
 14200	                        .id("right-guide-more-menu")
 14201	                        .absolute()
 14202	                        .top(relative(1.0))
 14203	                        .right_0()
 14204	                        .mt(px(4.0))
 14205	                        .child(
 14206	                            div()
 14207	                                .min_w(px(380.0))
 14208	                                .max_w(px(480.0))
 14209	                                .p(px(4.0))
 14210	                                .rounded(px(radius::LG))
 14211	                                .bg(p.specific_menu)
 14212	                                .shadow_lg()
 14213	                                .child(content),
 14214	                        )
 14215	                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
 14216	                            this.right_more_menu_open = false;
 14217	                            cx.notify();
 14218	                        })),
 14219	                ));
 14220	            }
 14221	            guide = guide.child(more_card);
 14222	            // Oracle `.guide::after`: a collapsible tenth-height trailing
 14223	            // basis lifts the centred capsule chain by five percent of the pane.
 14224	            guide = guide.child(div().flex_shrink().h(relative(0.10)));
 14225	            body = body.child(guide);
 14226	        }
 14227	
 14228	        let mut surface = div()
 14229	            .relative()
 14230	            .flex()
 14231	            .flex_col()
 14232	            .flex_1()
 14233	            .min_w_0()
 14234	            .h_full()
 14235	            .bg(p.alias_bg_base)
 14236	            .border_l(px(0.5))
 14237	            .border_color(p.alias_border_l4)
 14238	            .text_color(p.alias_label_primary)
 14239	            .text_size(px(13.0))
 14240	            .child(strip)
 14241	            .child(body);
 14242	        if self.right_tab_drag.is_some() && !floating {
 14243	            surface = surface
 14244	                .child(
 14245	                    div()
 14246	                        .absolute()
 14247	                        .left_0()
 14248	                        .right_0()
 14249	                        .top(px(38.0))
 14250	                        .bottom_0()
 14251	                        .bg(p.alias_bg_base)
 14252	                        .opacity(0.72),
 14253	                )
 14254	                .child(
 14255	                    div()
 14256	                        .absolute()
 14257	                        .left_0()
 14258	                        .top(px(38.0))
 14259	                        .bottom_0()
 14260	                        .w(relative(0.5))
 14261	                        .p(px(8.0))
 14262	                        .pr(px(4.0))
 14263	                        .child(
 14264	                            div()
 14265	                                .flex()
 14266	                                .flex_col()
 14267	                                .flex_1()
 14268	                                .h_full()
 14269	                                .items_center()
 14270	                                .justify_center()
 14271	                                .gap(px(8.0))
 14272	                                .p(px(12.0))
 14273	                                .rounded(px(radius::LG))
 14274	                                .border(px(1.5))
 14275	                                .border_dashed()
 14276	                                .border_color(p.alias_border_l2)
 14277	                                .text_color(p.alias_label_tertiary)
 14278	                                .child(icon("compare-split-outline").size(20.0))
 14279	                                .child(sidebar_copy(cx, "dock.drop.left", &[])),
 14280	                        ),
 14281	                )
 14282	                .child(
 14283	                    div()
 14284	                        .absolute()
 14285	                        .right_0()
 14286	                        .top(px(38.0))
 14287	                        .bottom_0()
 14288	                        .w(relative(0.5))
 14289	                        .p(px(8.0))
 14290	                        .pl(px(4.0))
 14291	                        .child(
 14292	                            div()
 14293	                                .flex()
 14294	                                .flex_col()
 14295	                                .flex_1()
 14296	                                .h_full()
 14297	                                .items_center()
 14298	                                .justify_center()
 14299	                                .gap(px(8.0))
 14300	                                .p(px(12.0))
 14301	                                .rounded(px(radius::LG))
 14302	                                .border(px(1.5))
 14303	                                .border_dashed()
 14304	                                .border_color(p.alias_border_l2)
 14305	                                .text_color(p.alias_label_tertiary)
 14306	                                .child(icon("compare-split-outline").size(20.0))
 14307	                                .child(sidebar_copy(cx, "dock.drop.right", &[])),
 14308	                        ),
 14309	                );
 14310	        }
 14311	        if let Some(file_menu) = self.file_context_menu.clone() {
 14312	            #[derive(Clone, Copy)]
 14313	            enum FileMenuAction {
 14314	                Open,
 14315	                OpenExternal,
 14316	                Reveal,
 14317	                NewFile,
 14318	                NewFolder,
 14319	                Rename,
 14320	                Delete,
 14321	                CopyPath,
 14322	            }
 14323	
 14324	            let items: Vec<(usize, &str, FileMenuAction)> = vec![
 14325	                (0, "Open", FileMenuAction::Open),
 14326	                (1, "Open in app", FileMenuAction::OpenExternal),
 14327	                (2, "Reveal in Finder", FileMenuAction::Reveal),
 14328	                (3, "New file", FileMenuAction::NewFile),
 14329	                (4, "New folder", FileMenuAction::NewFolder),
 14330	                (5, "Rename", FileMenuAction::Rename),
 14331	                (6, "Delete", FileMenuAction::Delete),
 14332	                (7, "Copy path", FileMenuAction::CopyPath),
 14333	            ];
 14334	            let mut menu = div()
 14335	                .id("workspace-file-context-menu")
 14336	                .flex()
 14337	                .flex_col()
 14338	                .min_w(px(160.0))
 14339	                .p(px(4.0))
 14340	                .rounded(px(6.0))
 14341	                .border(px(0.5))
 14342	                .border_color(p.alias_border_l2)
 14343	                .bg(p.alias_bg_layer_2)
 14344	                .shadow_lg();
 14345	            for (index, label, action) in items {
 14346	                let menu_path = file_menu.path.clone();
 14347	                let directory = file_menu.directory;
 14348	                menu = menu.child(
 14349	                    div()
 14350	                        .id(SharedString::from(format!("file-menu-item-{index}")))
 14351	                        .h(px(28.0))
 14352	                        .px(px(8.0))
 14353	                        .flex()
 14354	                        .items_center()
 14355	                        .rounded(px(4.0))
 14356	                        .cursor_pointer()
 14357	                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 14358	                        .on_click(cx.listener(move |this, _, window, cx| {
 14359	                            this.file_context_menu = None;
 14360	                            match action {
 14361	                                FileMenuAction::Open => {
 14362	                                    if directory {
 14363	                                        this.files_navigator.update(cx, |view, cx| {
 14364	                                            view.controller.toggle(&menu_path);
 14365	                                            cx.notify();
 14366	                                        });
 14367	                                    } else {
 14368	                                        this.select_workspace_file(menu_path.clone(), cx);
 14369	                                    }
 14370	                                }
 14371	                                FileMenuAction::OpenExternal => {
 14372	                                    this.spawn_open_workspace_path(
 14373	                                        &menu_path,
 14374	                                        OpenTargetOperation::Default,
 14375	                                        cx,
 14376	                                    );
 14377	                                }
 14378	                                FileMenuAction::Reveal => {
 14379	                                    this.spawn_open_workspace_path(
 14380	                                        &menu_path,
 14381	                                        OpenTargetOperation::Reveal,
 14382	                                        cx,
 14383	                                    );
 14384	                                }
 14385	                                FileMenuAction::NewFile | FileMenuAction::NewFolder => {
 14386	                                    let base = if directory {
 14387	                                        menu_path.clone()
 14388	                                    } else {
 14389	                                        menu_path
 14390	                                            .rsplit_once('/')
 14391	                                            .map(|(parent, _)| parent.to_string())
 14392	                                            .unwrap_or_default()
 14393	                                    };
 14394	                                    let kind = if matches!(action, FileMenuAction::NewFile) {
 14395	                                        FileOperationKind::NewFile
 14396	                                    } else {
 14397	                                        FileOperationKind::NewFolder
 14398	                                    };
 14399	                                    this.begin_file_operation_at(kind, base, window, cx);
 14400	                                }
 14401	                                FileMenuAction::Rename => {
 14402	                                    this.begin_file_operation_at(
 14403	                                        FileOperationKind::Rename,
 14404	                                        menu_path.clone(),
 14405	                                        window,
 14406	                                        cx,
 14407	                                    );
 14408	                                }
 14409	                                FileMenuAction::Delete => {
 14410	                                    this.begin_file_operation_at(
 14411	                                        FileOperationKind::Delete,
 14412	                                        menu_path.clone(),
 14413	                                        window,
 14414	                                        cx,
 14415	                                    );
 14416	                                }
 14417	                                FileMenuAction::CopyPath => {
 14418	                                    if let Some(backend) = &this.workspace
 14419	                                        && let Ok(path) = backend.absolute_child(&menu_path)
 14420	                                    {
 14421	                                        cx.write_to_clipboard(ClipboardItem::new_string(
 14422	                                            path.display().to_string(),
 14423	                                        ));
 14424	                                    }
 14425	                                }
 14426	                            }
 14427	                            cx.notify();
 14428	                        }))
 14429	                        .child(label),
 14430	                );
 14431	            }
 14432	            surface = surface.child(deferred(
 14433	                anchored()
 14434	                    .position(point(px(file_menu.x), px(file_menu.y)))
 14435	                    .snap_to_window_with_margin(px(12.0))
 14436	                    .child(menu),
 14437	            ));
 14438	        }
 14439	        if let Some(menu_key) = self.right_tab_menu.clone()
 14440	            && pane.tabs.iter().any(|tab| occurrence_key(tab) == menu_key)
 14441	        {
 14442	            let keys: Vec<String> = pane.tabs.iter().map(occurrence_key).collect();
 14443	            let position = keys.iter().position(|key| key == &menu_key).unwrap_or(0);
 14444	            let other_keys: Vec<String> = keys
 14445	                .iter()
 14446	                .filter(|key| **key != menu_key)
 14447	                .cloned()
 14448	                .collect();
 14449	            let right_keys: Vec<String> = keys.iter().skip(position + 1).cloned().collect();
 14450	            let close_target = menu_key.clone();
 14451	            let close_enabled = self.right_tab_closeable(&menu_key);
 14452	            let mut menu = div()
 14453	                .id("right-dock-tab-menu")
 14454	                .absolute()
 14455	                .top(px(38.0))
 14456	                .left(px(8.0))
 14457	                .flex()
 14458	                .flex_col()
 14459	                .min_w(px(96.0))
 14460	                .p(px(4.0))
 14461	                .rounded(px(6.0))
 14462	                .border(px(0.5))
 14463	                .border_color(p.alias_border_l2)
 14464	                .bg(p.alias_bg_layer_2)
 14465	                .shadow_lg()
 14466	                .child(
 14467	                    div()
 14468	                        .id("right-tab-menu-close")
 14469	                        .h(px(28.0))
 14470	                        .px(px(8.0))
 14471	                        .flex()
 14472	                        .items_center()
 14473	                        .rounded(px(4.0))
 14474	                        .cursor_pointer()
 14475	                        .when(!close_enabled, |this| {
 14476	                            this.opacity(0.45).cursor(CursorStyle::Arrow)
 14477	                        })
 14478	                        .hover(move |style| {
 14479	                            if close_enabled {
 14480	                                style.bg(p.alias_interactive_bg_hover)
 14481	                            } else {
 14482	                                style
 14483	                            }
 14484	                        })
 14485	                        .on_click(cx.listener(move |this, _, _, cx| {
 14486	                            this.right_tab_menu = None;
 14487	                            if close_enabled {
 14488	                                this.close_terminal_tab(&close_target);
 14489	                            }
 14490	                            cx.notify();
 14491	                        }))
 14492	                        .child(sidebar_copy(cx, "menu.close", &[])),
 14493	                )
 14494	                .child(
 14495	                    div()
 14496	                        .id("right-tab-menu-close-others")
 14497	                        .h(px(28.0))
 14498	                        .px(px(8.0))
 14499	                        .flex()
 14500	                        .items_center()
 14501	                        .rounded(px(4.0))
 14502	                        .cursor_pointer()
 14503	                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 14504	                        .on_click(cx.listener(move |this, _, _, cx| {
 14505	                            this.right_tab_menu = None;
 14506	                            for key in other_keys.clone() {
 14507	                                if this.right_tab_closeable(&key) {
 14508	                                    this.close_terminal_tab(&key);
 14509	                                }
 14510	                            }
 14511	                            cx.notify();
 14512	                        }))
 14513	                        .child(sidebar_copy(cx, "menu.closeOthers", &[])),
 14514	                );
 14515	            if !right_keys.is_empty() {
 14516	                menu = menu.child(
 14517	                    div()
 14518	                        .id("right-tab-menu-close-right")
 14519	                        .h(px(28.0))
 14520	                        .px(px(8.0))
 14521	                        .flex()
 14522	                        .items_center()
 14523	                        .rounded(px(4.0))
 14524	                        .cursor_pointer()
 14525	                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 14526	                        .on_click(cx.listener(move |this, _, _, cx| {
 14527	                            this.right_tab_menu = None;
 14528	                            for key in right_keys.clone() {
 14529	                                if this.right_tab_closeable(&key) {
 14530	                                    this.close_terminal_tab(&key);
 14531	                                }
 14532	                            }
 14533	                            cx.notify();
 14534	                        }))
 14535	                        .child(sidebar_copy(cx, "menu.closeRight", &[])),
 14536	                );
 14537	            }
 14538	            surface = surface.child(menu);
 14539	        }
 14540	        surface.into_any_element()
 14541	    }
 14542	
 14543	    fn cycle_locale(&mut self, cx: &mut Context<Self>) {
 14544	        let current = cx.global::<Catalog>().locale();
 14545	        let index = Locale::ALL.iter().position(|l| *l == current).unwrap_or(0);
 14546	        let next = Locale::ALL[(index + 1) % Locale::ALL.len()];
 14547	        cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(next));
 14548	        let lifecycle = self.notification_client.lifecycle.clone();
 14549	        cx.spawn(async move |_, _| locale_changed(&lifecycle, next.code()).await)
 14550	            .detach();
 14551	        self.persist_setting("locale", "preference", json!(next.code()));
 14552	        cx.notify();
 14553	    }
 14554	
 14555	    fn settings_rows(&self, cx: &App) -> Rc<Vec<SettingsSectionRow>> {
 14556	        let locale = cx.global::<Catalog>().locale();
 14557	        let rows = self.settings_sections.rows(locale);
 14558	        if rows
 14559	            .iter()
 14560	            .any(|row| row.id.as_str() == "remote-connection")
 14561	        {
 14562	            return rows;
 14563	        }
 14564	        let mut combined = rows.as_ref().clone();
 14565	        combined.push(SettingsSectionRow {
 14566	            id: "remote-connection".into(),
 14567	            order: 25,
 14568	            label: remote_connection::remote_connection_copy(locale.code(), "title").into(),
 14569	        });
 14570	        combined.sort_by_key(|row| row.order);
 14571	        Rc::new(combined)
 14572	    }
 14573	
 14574	    fn drain_remote_connection_clipboard(&mut self, cx: &mut Context<Self>) {
 14575	        while let Ok((text, done)) = self.remote_connection_clipboard_receiver.try_recv() {
 14576	            cx.write_to_clipboard(ClipboardItem::new_string(text));
 14577	            let _ = done.send(true);
 14578	        }
 14579	    }
 14580	
 14581	    fn ensure_remote_connection_probe(&mut self, cx: &mut Context<Self>) {
 14582	        self.drain_remote_connection_clipboard(cx);
 14583	        if self.remote_connection_available || self.remote_connection_probe_started {
 14584	            return;
 14585	        }
 14586	        self.remote_connection_probe_started = true;
 14587	        let bridge = self.host_bridge.clone();
 14588	        cx.spawn(async move |entity, cx| {
 14589	            let result = remote_connection_call_raw(
 14590	                &bridge,
 14591	                "remoteConnection/status",
 14592	                json!({ "id": null }),
 14593	            )
 14594	            .await;
 14595	            let _ = entity.update(cx, |this, cx| {
 14596	                this.finish_remote_connection_probe(result, cx);
 14597	            });
 14598	        })
 14599	        .detach();
 14600	    }
 14601	
 14602	    fn finish_remote_connection_probe(
 14603	        &mut self,
 14604	        result: Result<Value, HostRpcError>,
 14605	        cx: &mut Context<Self>,
 14606	    ) {
 14607	        match result {
 14608	            Ok(_) => {
 14609	                self.remote_connection_available = true;
 14610	                self.create_remote_connection_composition();
 14611	            }
 14612	            Err(error) if remote_connection_method_missing(&error) => {
 14613	                // The oracle mounts the generated facade before it knows whether the
 14614	                // Host exports the method; endpoint absence must therefore settle as
 14615	                // the panel's load-failure state rather than a perpetual spinner.
 14616	                self.remote_connection_available = true;
 14617	                self.create_remote_connection_composition();
 14618	            }
 14619	            Err(error)
 14620	                if !error.code.starts_with("gateway/") && !error.code.starts_with("transport/") =>
 14621	            {
 14622	                // A feature business error still proves that the composed endpoint exists.
 14623	                self.remote_connection_available = true;
 14624	                self.create_remote_connection_composition();
 14625	            }
 14626	            Err(_) => {
 14627	                // Host startup/transport failure is not evidence of absence; retry on next open.
 14628	                self.remote_connection_probe_started = false;
 14629	            }
 14630	        }
 14631	        if self.remote_connection.is_some()
 14632	            && self.settings_state.active_id.as_deref() == Some("remote-connection")
 14633	        {
 14634	            self.activate_remote_connection_settings(cx);
 14635	        }
 14636	        cx.notify();
 14637	    }
 14638	
 14639	    fn create_remote_connection_composition(&mut self) {
 14640	        if self.remote_connection.is_some() {
 14641	            return;
 14642	        }
 14643	        let remote = NativeRemoteConnectionRemote::new(self.host_bridge.clone());
 14644	        let remotes = remote_connection::RemoteConnectionRemotes {
 14645	            connection: remote.clone(),
 14646	            login_link: remote.clone(),
 14647	            pairing_decisions: remote.clone(),
 14648	            pairing_requests: remote,
 14649	        };
 14650	        let clipboard = NativeClipboardWriter::new(self.remote_connection_clipboard_sender.clone());
 14651	        // Native GPUI owns the browser-feature face here; true enables the oracle's
 14652	        // login-address invalidation wiring while browser-only slot registration remains absent.
 14653	        let composition = RemoteConnectionComposition::new(remotes, clipboard, true);
 14654	        composition.activate_pairing_approval();
 14655	        let mut unsubscribe: Vec<Box<dyn Fn() + Send + Sync>> = Vec::new();
 14656	        macro_rules! observe_remote_store {
 14657	            ($store:expr) => {{
 14658	                let store = ($store).clone();
 14659	                let events = Arc::new(std::sync::Mutex::new(self.host_events.clone()));
 14660	                unsubscribe.push(store.subscribe(Box::new(move || {
 14661	                    if let Ok(events) = events.lock() {
 14662	                        let _ = events.send(HostEvent {
 14663	                            method: "remoteConnection/changed",
 14664	                            result: Ok(json!(true)),
 14665	                        });
 14666	                    }
 14667	                })));
 14668	            }};
 14669	        }
 14670	        observe_remote_store!(composition.connection.store);
 14671	        observe_remote_store!(composition.login_link.store);
 14672	        observe_remote_store!(composition.approval.state);
 14673	        self._remote_connection_unsubscribers = unsubscribe;
 14674	        self.remote_connection = Some(composition);
 14675	    }
 14676	
 14677	    fn activate_remote_connection_settings(&mut self, cx: &mut Context<Self>) {
 14678	        self.ensure_remote_connection_probe(cx);
 14679	        let Some(composition) = self.remote_connection.clone() else {
 14680	            return;
 14681	        };
 14682	        composition.activate_pairing_approval();
 14683	        let initial = {
 14684	            let state = composition.connection.store.get_snapshot();
 14685	            state.deployment.is_none() && state.phase == RemoteConnectionPhase::Loading
 14686	        };
 14687	        if initial {
 14688	            let connection = composition.connection.clone();
 14689	            self.runtime_handle
 14690	                .spawn(async move { connection.load().await });
 14691	        }
 14692	        let inactive = self
 14693	            .remote_connection_pairing_task
 14694	            .as_ref()
 14695	            .map(|task| task.is_finished())
 14696	            .unwrap_or(true);
 14697	        if inactive {
 14698	            let mut stream = composition.pairing_requests.open();
 14699	            let pairing = self.remote_connection_pairing.clone();
 14700	            let events = self.host_events.clone();
 14701	            self.remote_connection_pairing_task = Some(self.runtime_handle.spawn(async move {
 14702	                while let Some(outcome) = stream.next().await {
 14703	                    *pairing.lock().expect("pairing projection poisoned") = Some(outcome);
 14704	                    let _ = events.send(HostEvent {
 14705	                        method: "remoteConnection/changed",
 14706	                        result: Ok(json!(true)),
 14707	                    });
 14708	                }
 14709	            }));
 14710	        }
 14711	    }
 14712	
 14713	    fn leave_remote_connection_settings(&mut self) {
 14714	        if let Some(composition) = &self.remote_connection {
 14715	            composition.settings_leave();
 14716	        }
 14717	        if let Some(task) = self.remote_connection_pairing_task.take() {
 14718	            task.abort();
 14719	        }
 14720	        *self
 14721	            .remote_connection_pairing
 14722	            .lock()
 14723	            .expect("pairing projection poisoned") = None;
 14724	    }
 14725	
 14726	    fn settings_row(
 14727	        &self,
 14728	        title: impl Into<SharedString>,
 14729	        description: Option<SharedString>,
 14730	        control: Option<gpui::AnyElement>,
 14731	        cx: &App,
 14732	    ) -> Div {
 14733	        let p = cx.theme().palette;
 14734	        // Shared settings row text (Language/Permission/Upload rows): 4px
 14735	        // title-description rhythm and a 48px wide-row gutter before control.
 14736	        let mut text = div()
 14737	            .flex()
 14738	            .flex_col()
 14739	            .flex_1()
 14740	            .min_w_0()
 14741	            .gap(px(4.0))
 14742	            .pr(px(48.0))
 14743	            .child(
 14744	                truncated(title.into())
 14745	                    .text_size(px(14.0))
 14746	                    .line_height(px(22.0))
 14747	                    .text_color(p.alias_label_primary),
 14748	            );
 14749	        if let Some(description) = description {
 14750	            text = text.child(
 14751	                div()
 14752	                    .text_size(px(12.0))
 14753	                    .line_height(px(18.0))
 14754	                    .text_color(p.alias_label_tertiary)
 14755	                    .child(description),
 14756	            );
 14757	        }
 14758	        let mut row = div()
 14759	            .flex()
 14760	            .items_center()
 14761	            .justify_between()
 14762	            .gap(px(24.0))
 14763	            .py(px(16.0))
 14764	            .border_b(px(0.5))
 14765	            .border_color(p.alias_border_l2)
 14766	            .child(text);
 14767	        if let Some(control) = control {
 14768	            row = row.child(control);
 14769	        }
 14770	        row
 14771	    }
 14772	
 14773	    fn settings_button(
 14774	        &self,
 14775	        id: &'static str,
 14776	        label: SharedString,
 14777	        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
 14778	        cx: &mut Context<Self>,
 14779	    ) -> gpui::AnyElement {
 14780	        let p = cx.theme().palette;
 14781	        div()
 14782	            .id(id)
 14783	            .flex()
 14784	            .items_center()
 14785	            .justify_center()
 14786	            .h(px(36.0))
 14787	            .px(px(14.0))
 14788	            .gap(px(12.0))
 14789	            .rounded(px(radius::MD))
 14790	            .bg(p.alias_bg_module_platform)
 14791	            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
 14792	            .cursor_pointer()
 14793	            .text_size(px(14.0))
 14794	            .line_height(px(22.0))
 14795	            .text_color(p.alias_label_primary)
 14796	            .child(label)
 14797	            .child(icon("chevron-down-outline").size(16.0))
 14798	            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
 14799	            .into_any_element()
 14800	    }
 14801	
 14802	    fn remote_settings_button(
 14803	        &self,
 14804	        id: impl Into<gpui::ElementId>,
 14805	        label: SharedString,
 14806	        enabled: bool,
 14807	        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
 14808	        cx: &mut Context<Self>,
 14809	    ) -> gpui::AnyElement {
 14810	        let p = cx.theme().palette;
 14811	        div()
 14812	            .id(id)
 14813	            .flex()
 14814	            .items_center()
 14815	            .justify_center()
 14816	            .min_w(px(72.0))
 14817	            .h(px(30.0))
 14818	            .px(px(10.0))
 14819	            .rounded(px(radius::MD))
 14820	            .bg(p.alias_bg_module_platform)
 14821	            .hover(move |s| {
 14822	                if enabled {
 14823	                    s.bg(p.alias_interactive_bg_hover)
 14824	                } else {
 14825	                    s
 14826	                }
 14827	            })
 14828	            .cursor_pointer()
 14829	            .text_size(px(12.0))
 14830	            .text_color(if enabled {
 14831	                p.alias_label_primary
 14832	            } else {
 14833	                p.alias_label_tertiary
 14834	            })
 14835	            .child(label)
 14836	            .on_click(cx.listener(move |this, _, window, cx| {
 14837	                if enabled {
 14838	                    on_click(this, window, cx)
 14839	                }
 14840	            }))
 14841	            .into_any_element()
 14842	    }
 14843	
 14844	    fn remote_connection_settings_body(&mut self, cx: &mut Context<Self>) -> Div {
 14845	        self.drain_remote_connection_clipboard(cx);
 14846	        let locale = cx.global::<Catalog>().locale();
 14847	        let language = locale.code();
 14848	        let t = |key: &str| remote_connection::remote_connection_copy(language, key);
 14849	        let p = cx.theme().palette;
 14850	        let mut error_fill = p.alias_state_error_primary;
 14851	        error_fill.a = 0.1;
 14852	        let mut caution_stroke = p.alias_state_warn_primary;
 14853	        caution_stroke.a = 0.4;
 14854	        let mut section = div().flex().flex_col().w_full().gap(px(12.0)).child(
 14855	            div()
 14856	                .text_size(px(16.0))
 14857	                .line_height(px(24.0))
 14858	                .font_weight(FontWeight::MEDIUM)
 14859	                .text_color(p.alias_label_primary)
 14860	                .child(t("title")),
 14861	        );
 14862	        let Some(composition) = self.remote_connection.clone() else {
 14863	            return div().flex().flex_col().w_full().gap(px(12.0)).child(
 14864	                div()
 14865	                    .flex()
 14866	                    .items_center()
 14867	                    .justify_center()
 14868	                    .min_h(px(160.0))
 14869	                    .child(state_dot(
 14870	                        StateDotState::Ongoing,
 14871	                        Some(20.0),
 14872	                        StateDotAppearance::Dot,
 14873	                        false,
 14874	                        "remote-connection-loading",
 14875	                        cx,
 14876	                    )),
 14877	            );
 14878	        };
 14879	
 14880	        let connection_state = composition.connection.store.get_snapshot();
 14881	        let link_state = composition.login_link.store.get_snapshot();
 14882	        let approval_state = composition.approval.state.get_snapshot();
 14883	        if remote_connection::section_initial_loading(&connection_state) {
 14884	            return div().flex().flex_col().w_full().gap(px(12.0)).child(
 14885	                div()
 14886	                    .flex()
 14887	                    .items_center()
 14888	                    .justify_center()
 14889	                    .min_h(px(160.0))
 14890	                    .child(state_dot(
 14891	                        StateDotState::Ongoing,
 14892	                        Some(20.0),
 14893	                        StateDotAppearance::Dot,
 14894	                        false,
 14895	                        "remote-connection-initial-loading",
 14896	                        cx,
 14897	                    )),
 14898	            );
 14899	        }
 14900	        {
 14901	            let notice =
 14902	                remote_connection::connection_notice(&connection_state, |key| t(key).to_owned());
 14903	            let access_card_top_margin = matches!(notice, ConnectionNoticeModel::Description);
 14904	            match notice {
 14905	                ConnectionNoticeModel::Hidden => {}
 14906	                ConnectionNoticeModel::Description => {
 14907	                    section = section.child(
 14908	                        div()
 14909	                            .text_size(px(14.0))
 14910	                            .line_height(px(22.0))
 14911	                            .text_color(p.alias_label_tertiary)
 14912	                            .child(t("addressDescription")),
 14913	                    );
 14914	                }
 14915	                ConnectionNoticeModel::Caution { message, steps } => {
 14916	                    let mut caution_body = div()
 14917	                        .flex()
 14918	                        .flex_col()
 14919	                        .gap(px(4.0))
 14920	                        .min_w_0()
 14921	                        .text_size(px(13.0))
 14922	                        .line_height(px(20.0))
 14923	                        .text_color(p.alias_label_primary)
 14924	                        .child(message);
 14925	                    for step in steps {
 14926	                        caution_body = caution_body.child(step);
 14927	                    }
 14928	                    section = section.child(
 14929	                        div()
 14930	                            .flex()
 14931	                            .items_start()
 14932	                            .gap(px(8.0))
 14933	                            .p(px(12.0))
 14934	                            .rounded(px(radius::LG))
 14935	                            .border(px(0.5))
 14936	                            .border_color(caution_stroke)
 14937	                            .bg(p.alias_state_warn_tertiary)
 14938	                            .child(
 14939	                                div()
 14940	                                    .flex_none()
 14941	                                    .mt(px(2.0))
 14942	                                    .text_color(p.alias_state_warn_primary)
 14943	                                    .child(icon("warning-outline").size(16.0)),
 14944	                            )
 14945	                            .child(caution_body),
 14946	                    );
 14947	                }
 14948	            }
 14949	
 14950	            let access = remote_connection::access_address_card(&connection_state, &link_state);
 14951	            let mut access_card = div()
 14952	                .flex()
 14953	                .flex_col()
 14954	                .gap(px(16.0))
 14955	                .when(access_card_top_margin, |this| this.mt(px(12.0)))
 14956	                .p(px(16.0))
 14957	                .rounded(px(radius::XL))
 14958	                .border(px(0.5))
 14959	                .border_color(p.alias_border_l4)
 14960	                .bg(p.alias_bg_layer_2)
 14961	                .child(
 14962	                    div()
 14963	                        .text_size(px(14.0))
 14964	                        .line_height(px(22.0))
 14965	                        .font_weight(FontWeight::MEDIUM)
 14966	                        .text_color(p.alias_label_primary)
 14967	                        .child(t("addressTitle")),
 14968	                );
 14969	            if !connection_state
 14970	                .deployment
 14971	                .as_ref()
 14972	                .is_some_and(|deployment| deployment.available())
 14973	                && let Some(error) = access.error
 14974	            {
 14975	                let key = match error {
 14976	                    RemoteConnectionFailure::LoadFailed => "loadFailed",
 14977	                    RemoteConnectionFailure::CreateFailed => "createFailed",
 14978	                    RemoteConnectionFailure::CancelFailed => "cancelFailed",
 14979	                    RemoteConnectionFailure::StatusFailed => "statusFailed",
 14980	                };
 14981	                access_card = access_card
 14982	                    .child(
 14983	                        div()
 14984	                            .px(px(12.0))
 14985	                            .py(px(10.0))
 14986	                            .rounded(px(radius::MD))
 14987	                            .bg(error_fill)
 14988	                            .text_size(px(13.0))
 14989	                            .line_height(px(20.0))
 14990	                            .text_color(p.alias_state_error_primary)
 14991	                            .child(t(key)),
 14992	                    )
 14993	                    .child(self.remote_settings_button(
 14994	                        "remote-connection-access-retry",
 14995	                        t("retry").into(),
 14996	                        true,
 14997	                        |this, _, _| {
 14998	                            if let Some(composition) = this.remote_connection.clone() {
 14999	                                let connection = composition.connection.clone();
 15000	                                let link = composition.login_link.clone();
 15001	                                this.runtime_handle.spawn(async move {
 15002	                                    connection.load().await;
 15003	                                    link.load().await;
 15004	                                });
 15005	                            }
 15006	                        },
 15007	                        cx,
 15008	                    ));
 15009	            }
 15010	            if let Some(displayed_url) = access.displayed_url.clone() {
 15011	                let copy = self.remote_settings_button(
 15012	                    "remote-connection-copy-link",
 15013	                    t("copyLink").into(),
 15014	                    !access.copy_disabled,
 15015	                    |this, _, _| {
 15016	                        if let Some(composition) = this.remote_connection.clone() {
 15017	                            let link = composition.login_link.clone();
 15018	                            this.runtime_handle.spawn(async move { link.copy().await });
 15019	                        }
 15020	                    },
 15021	                    cx,
 15022	                );
 15023	                access_card = access_card.child(
 15024	                    div()
 15025	                        .flex()
 15026	                        .items_center()
 15027	                        .gap(px(12.0))
 15028	                        .child(
 15029	                            div()
 15030	                                .flex_1()
 15031	                                .min_w_0()
 15032	                                .h(px(28.0))
 15033	                                .items_center()
 15034	                                .px(px(10.0))
 15035	                                .rounded(px(radius::SM))
 15036	                                .border(px(0.5))
 15037	                                .border_color(p.alias_border_l2)
 15038	                                .text_size(px(13.0))
 15039	                                .line_height(px(20.0))
 15040	                                .text_color(p.alias_label_primary)
 15041	                                .child(truncated(displayed_url)),
 15042	                        )
 15043	                        .child(copy),
 15044	                );
 15045	            }
 15046	            if access.show_credential_warning {
 15047	                access_card = access_card.child(
 15048	                    div()
 15049	                        .flex()
 15050	                        .flex_col()
 15051	                        .gap(px(4.0))
 15052	                        .p(px(10.0))
 15053	                        .rounded(px(radius::MD))
 15054	                        .bg(p.alias_bg_layer_2)
 15055	                        .text_size(px(12.0))
 15056	                        .line_height(px(18.0))
 15057	                        .text_color(p.alias_state_warn_primary)
 15058	                        .child(t("linkWarningTitle"))
 15059	                        .child(t("linkWarning"))
 15060	                        .when(access.http, |this| this.child(t("httpWarning"))),
 15061	                );
 15062	            }
 15063	            section = section.child(access_card);
 15064	
 15065	            let available = connection_state
 15066	                .deployment
 15067	                .as_ref()
 15068	                .is_some_and(|deployment| deployment.available());
 15069	            if available {
 15070	                let qr = remote_connection::qr_login_card(&connection_state);
 15071	                let generate_label = if qr.regenerate {
 15072	                    t("regenerate")
 15073	                } else {
 15074	                    t("generate")
 15075	                };
 15076	                let generate = self.remote_settings_button(
 15077	                    "remote-connection-generate",
 15078	                    generate_label.into(),
 15079	                    !qr.busy,
 15080	                    |this, _, _| {
 15081	                        if let Some(composition) = this.remote_connection.clone() {
 15082	                            let connection = composition.connection.clone();
 15083	                            this.runtime_handle
 15084	                                .spawn(async move { connection.create().await });
 15085	                        }
 15086	                    },
 15087	                    cx,
 15088	                );
 15089	                let mut actions = div().flex().items_center().gap(px(8.0)).child(generate);
 15090	                if qr.show_cancel {
 15091	                    actions = actions.child(self.remote_settings_button(
 15092	                        "remote-connection-cancel",
 15093	                        t("cancel").into(),
 15094	                        !qr.busy,
 15095	                        |this, _, _| {
 15096	                            if let Some(composition) = this.remote_connection.clone() {
 15097	                                let connection = composition.connection.clone();
 15098	                                this.runtime_handle
 15099	                                    .spawn(async move { connection.cancel().await });
 15100	                            }
 15101	                        },
 15102	                        cx,
 15103	                    ));
 15104	                }
 15105	                let mut qr_card = div()
 15106	                    .flex()
 15107	                    .flex_col()
 15108	                    .gap(px(16.0))
 15109	                    .p(px(16.0))
 15110	                    .rounded(px(radius::XL))
 15111	                    .border(px(0.5))
 15112	                    .border_color(p.alias_border_l4)
 15113	                    .bg(p.alias_bg_layer_2)
 15114	                    .child(
 15115	                        div()
 15116	                            .flex()
 15117	                            .items_center()
 15118	                            .justify_between()
 15119	                            .gap(px(12.0))
 15120	                            .child(
 15121	                                div()
 15122	                                    .text_size(px(14.0))
 15123	                                    .line_height(px(22.0))
 15124	                                    .font_weight(FontWeight::MEDIUM)
 15125	                                    .text_color(p.alias_label_primary)
 15126	                                    .child(t("qrTitle")),
 15127	                            )
 15128	                            .child(actions),
 15129	                    );
 15130	                if qr.show_qr_body {
 15131	                    let mut body = div().flex().flex_col().gap(px(12.0));
 15132	                    if let Some(url) = qr.visible_ticket_url.clone() {
 15133	                        body = body.child(
 15134	                            div()
 15135	                                .p(px(8.0))
 15136	                                .rounded(px(radius::MD))
 15137	                                .bg(gpui::white())
 15138	                                .child(remote_qr_element(&url, gpui::black(), gpui::white())),
 15139	                        );
 15140	                    }
 15141	                    if qr.busy {
 15142	                        let key = match qr.progress_label.unwrap_or(RemoteConnectionPhase::Loading)
 15143	                        {
 15144	                            RemoteConnectionPhase::Creating => "creating",
 15145	                            RemoteConnectionPhase::Cancelling => "cancelling",
 15146	                            _ => "loading",
 15147	                        };
 15148	                        body = body.child(
 15149	                            div()
 15150	                                .text_size(px(12.0))
 15151	                                .text_color(p.alias_label_secondary)
 15152	                                .child(t(key)),
 15153	                        );
 15154	                    }
 15155	                    if qr.show_details {
 15156	                        body = body.child(
 15157	                            div()
 15158	                                .text_size(px(12.0))
 15159	                                .text_color(p.alias_label_secondary)
 15160	                                .child(
 15161	                                    t("expires")
 15162	                                        .replace("{seconds}", &qr.remaining_seconds.to_string()),
 15163	                                ),
 15164	                        );
 15165	                        body = body.child(
 15166	                            div()
 15167	                                .flex()
 15168	                                .flex_col()
 15169	                                .gap(px(4.0))
 15170	                                .p(px(10.0))
 15171	                                .rounded(px(radius::MD))
 15172	                                .bg(p.alias_bg_layer_2)
 15173	                                .text_size(px(12.0))
 15174	                                .line_height(px(18.0))
 15175	                                .text_color(p.alias_state_warn_primary)
 15176	                                .child(t("warningTitle"))
 15177	                                .child(t("warning"))
 15178	                                .when(qr.http, |this| this.child(t("httpWarning"))),
 15179	                        );
 15180	                    }
 15181	                    if qr.expired_notice {
 15182	                        body = body.child(
 15183	                            div()
 15184	                                .text_size(px(12.0))
 15185	                                .text_color(p.alias_state_error_primary)
 15186	                                .child(t("expired")),
 15187	                        );
 15188	                    }
 15189	                    if let Some(settled) = qr.settled_notice {
 15190	                        let key = match settled {
 15191	                            RemoteConnectionPhase::Used => "used",
 15192	                            _ => "replaced",
 15193	                        };
 15194	                        body = body.child(
 15195	                            div()
 15196	                                .text_size(px(12.0))
 15197	                                .text_color(p.alias_label_secondary)
 15198	                                .child(t(key)),
 15199	                        );
 15200	                    }
 15201	                    if let Some(error) = qr.error {
 15202	                        let key = match error {
 15203	                            RemoteConnectionFailure::LoadFailed => "loadFailed",
 15204	                            RemoteConnectionFailure::CreateFailed => "createFailed",
 15205	                            RemoteConnectionFailure::CancelFailed => "cancelFailed",
 15206	                            RemoteConnectionFailure::StatusFailed => "statusFailed",
 15207	                        };
 15208	                        body = body.child(
 15209	                            div()
 15210	                                .text_size(px(12.0))
 15211	                                .text_color(p.alias_state_error_primary)
 15212	                                .child(t(key)),
 15213	                        );
 15214	                    }
 15215	                    if qr.show_retry {
 15216	                        body = body.child(self.remote_settings_button(
 15217	                            "remote-connection-retry",
 15218	                            t("retry").into(),
 15219	                            true,
 15220	                            |this, _, _| {
 15221	                                if let Some(composition) = this.remote_connection.clone() {
 15222	                                    let connection = composition.connection.clone();
 15223	                                    let link = composition.login_link.clone();
 15224	                                    this.runtime_handle.spawn(async move {
 15225	                                        connection.load().await;
 15226	                                        link.load().await;
 15227	                                    });
 15228	                                }
 15229	                            },
 15230	                            cx,
 15231	                        ));
 15232	                    }
 15233	                    qr_card = qr_card.child(body);
 15234	                }
 15235	                section = section.child(qr_card);
 15236	            }
 15237	        }
 15238	
 15239	        if approval_state.available {
 15240	            let pairing_outcome = self
 15241	                .remote_connection_pairing
 15242	                .lock()
 15243	                .expect("pairing projection poisoned")
 15244	                .clone();
 15245	            let mut pairing_card = div()
 15246	                .flex()
 15247	                .flex_col()
 15248	                .gap(px(16.0))
 15249	                .p(px(16.0))
 15250	                .rounded(px(radius::XL))
 15251	                .border(px(0.5))
 15252	                .border_color(p.alias_border_l4)
 15253	                .bg(p.alias_bg_layer_2)
 15254	                .child(
 15255	                    div()
 15256	                        .text_size(px(14.0))
 15257	                        .line_height(px(22.0))
 15258	                        .font_weight(FontWeight::MEDIUM)
 15259	                        .text_color(p.alias_label_primary)
 15260	                        .child(t("pairing.title")),
 15261	                )
 15262	                .child(
 15263	                    div()
 15264	                        .text_size(px(13.0))
 15265	                        .line_height(px(20.0))
 15266	                        .text_color(p.alias_label_secondary)
 15267	                        .child(t("pairing.description")),
 15268	                );
 15269	            match pairing_outcome {
 15270	                None => {
 15271	                    pairing_card = pairing_card.child(
 15272	                        div().flex().justify_center().py(px(16.0)).child(state_dot(
 15273	                            StateDotState::Ongoing,
 15274	                            None,
 15275	                            StateDotAppearance::Dot,
 15276	                            false,
 15277	                            "remote-pairing-loading",
 15278	                            cx,
 15279	                        )),
 15280	                    );
 15281	                }
 15282	                Some(RemoteOutcome::Err { .. }) => {
 15283	                    pairing_card = pairing_card
 15284	                        .child(
 15285	                            div()
 15286	                                .text_size(px(13.0))
 15287	                                .line_height(px(20.0))
 15288	                                .text_color(p.alias_state_error_primary)
 15289	                                .child(t("pairing.readFailed")),
 15290	                        )
 15291	                        .child(self.remote_settings_button(
 15292	                            "remote-pairing-retry",
 15293	                            t("pairing.retry").into(),
 15294	                            true,
 15295	                            |this, _, cx| {
 15296	                                if let Some(task) = this.remote_connection_pairing_task.take() {
 15297	                                    task.abort();
 15298	                                }
 15299	                                *this
 15300	                                    .remote_connection_pairing
 15301	                                    .lock()
 15302	                                    .expect("pairing projection poisoned") = None;
 15303	                                this.activate_remote_connection_settings(cx);
 15304	                            },
 15305	                            cx,
 15306	                        ));
 15307	                }
 15308	                Some(RemoteOutcome::Ok { value }) => {
 15309	                    if !value.requests.is_empty() {
 15310	                        pairing_card = pairing_card.child(
 15311	                            div()
 15312	                                .text_size(px(12.0))
 15313	                                .line_height(px(18.0))
 15314	                                .text_color(p.alias_state_warn_primary)
 15315	                                .child(t("pairing.permission")),
 15316	                        );
 15317	                    }
 15318	                    for request in value.requests.iter().take(64) {
 15319	                        let id = request.id.clone();
 15320	                        let approve = self.remote_settings_button(
 15321	                            SharedString::from(format!("remote-pairing-approve-{id}")),
 15322	                            t("pairing.approve").into(),
 15323	                            !approval_state.busy,
 15324	                            move |this, _, _| {
 15325	                                if let Some(composition) = this.remote_connection.clone() {
 15326	                                    let approval = composition.approval.clone();
 15327	                                    let id = id.clone();
 15328	                                    this.runtime_handle.spawn(async move {
 15329	                                        approval.decide(id, PairingDecision::Allow).await;
 15330	                                    });
 15331	                                }
 15332	                            },
 15333	                            cx,
 15334	                        );
 15335	                        let id = request.id.clone();
 15336	                        let deny = self.remote_settings_button(
 15337	                            SharedString::from(format!("remote-pairing-deny-{id}")),
 15338	                            t("pairing.deny").into(),
 15339	                            !approval_state.busy,
 15340	                            move |this, _, _| {
 15341	                                if let Some(composition) = this.remote_connection.clone() {
 15342	                                    let approval = composition.approval.clone();
 15343	                                    let id = id.clone();
 15344	                                    this.runtime_handle.spawn(async move {
 15345	                                        approval.decide(id, PairingDecision::Deny).await;
 15346	                                    });
 15347	                                }
 15348	                            },
 15349	                            cx,
 15350	                        );
 15351	                        let code = if request.code.chars().count() > 4 {
 15352	                            let prefix: String = request.code.chars().take(4).collect();
 15353	                            let rest: String = request.code.chars().skip(4).collect();
 15354	                            format!("{prefix} {rest}")
 15355	                        } else {
 15356	                            request.code.clone()
 15357	                        };
 15358	                        pairing_card = pairing_card.child(
 15359	                            div()
 15360	                                .flex()
 15361	                                .items_center()
 15362	                                .justify_between()
 15363	                                .gap(px(10.0))
 15364	                                .py(px(8.0))
 15365	                                .border_t(px(0.5))
 15366	                                .border_color(p.alias_border_l2)
 15367	                                .child(
 15368	                                    div()
 15369	                                        .flex()
 15370	                                        .flex_col()
 15371	                                        .gap(px(3.0))
 15372	                                        .child(
 15373	                                            div()
 15374	                                                .text_size(px(13.0))
 15375	                                                .text_color(p.alias_label_primary)
 15376	                                                .child(format!("{}: {code}", t("pairing.code"))),
 15377	                                        )
 15378	                                        .child(
 15379	                                            div()
 15380	                                                .text_size(px(11.0))
 15381	                                                .text_color(p.alias_label_tertiary)
 15382	                                                .child(format!(
 15383	                                                    "{}: {}",
 15384	                                                    t("pairing.sourceIp"),
 15385	                                                    request.source_ip.clone().unwrap_or_else(
 15386	                                                        || t("pairing.sourceIpUnknown").into()
 15387	                                                    )
 15388	                                                )),
 15389	                                        ),
 15390	                                )
 15391	                                .child(div().flex().gap(px(8.0)).child(approve).child(deny)),
 15392	                        );
 15393	                    }
 15394	                }
 15395	            }
 15396	            section = section.child(pairing_card);
 15397	        }
 15398	        section
 15399	    }
 15400	
 15401	    fn models_settings_body(&mut self, cx: &mut Context<Self>) -> Div {
 15402	        self.ensure_models_loaded(cx);
 15403	        div().w_full().child(self.models_section.clone())
 15404	    }
 15405	
 15406	    fn general_settings_body(&mut self, cx: &mut Context<Self>) -> Div {
 15407	        let locale = cx.global::<Catalog>().locale();
 15408	        let p = cx.theme().palette;
 15409	        let mut col = div().flex().flex_col().w_full();
 15410	
 15411	        let language_label = match locale {
 15412	            Locale::Zh => "中文",
 15413	            Locale::En => "English",
 15414	            Locale::Ja => "日本語",
 15415	            Locale::Es => "Español",
 15416	            Locale::Fr => "Français",
 15417	            Locale::De => "Deutsch",
 15418	            Locale::Ru => "Русский",
 15419	            Locale::Pt => "Português",
 15420	        };
 15421	        let language_title = match locale {
 15422	            Locale::Zh => "语言",
 15423	            Locale::Ja => "言語",
 15424	            Locale::Es => "Idioma",
 15425	            Locale::Fr => "Langue",
 15426	            Locale::De => "Sprache",
 15427	            Locale::Ru => "Язык",
 15428	            Locale::Pt => "Idioma",
 15429	            Locale::En => "Language",
 15430	        };
 15431	        if self.settings_loading {
 15432	            col = col.child(
 15433	                div()
 15434	                    .py(px(8.0))
 15435	                    .text_size(px(13.0))
 15436	                    .text_color(p.alias_label_secondary)
 15437	                    .child(cx.t(ns::COMMON, "loading")),
 15438	            );
 15439	        }
 15440	        if self.settings_error.is_some() {
 15441	            col = col.child(
 15442	                div()
 15443	                    .py(px(8.0))
 15444	                    .text_size(px(13.0))
 15445	                    .text_color(p.alias_state_error_primary)
 15446	                    .child(cx.t(ns::COMMON, "load.failed")),
 15447	            );
 15448	        }
 15449	
 15450	        let permission_unavailable =
 15451	            self.settings_descriptor_ready && !self.settings_values.contains_key("permission");
 15452	        if !permission_unavailable {
 15453	            col = col.child(self.permission_picker.clone());
 15454	            let mut permission_error = self
 15455	                .permission_descriptor_error
 15456	                .clone()
 15457	                .or_else(|| self.permission_directory.failure().cloned())
 15458	                .or_else(|| self.permission_error.clone());
 15459	            if permission_error.is_none()
 15460	                && let Some(catalog) = self.permission_directory.value()
 15461	            {
 15462	                let configured = self
 15463	                    .setting("permission", "defaultPreset")
 15464	                    .and_then(Value::as_str);
 15465	                let revision = self
 15466	                    .settings_values
 15467	                    .get("permission")
 15468	                    .and_then(|namespace| namespace.get("revision"))
 15469	                    .and_then(Value::as_u64)
 15470	                    .unwrap_or(0);
 15471	                if catalog
 15472	                    .default_choices(configured, revision, self.settings_writable)
 15473	                    .is_err()
 15474	                {
 15475	                    permission_error =
 15476	                        Some("permission catalog does not advertise its current default".into());
 15477	                }
 15478	            }
 15479	            if let Some(error) = permission_error {
 15480	                col = col.child(
 15481	                    div()
 15482	                        .py(px(6.0))
 15483	                        .text_size(px(12.0))
 15484	                        .line_height(px(18.0))
 15485	                        .text_color(p.alias_label_tertiary)
 15486	                        .child(Self::bounded_text(&error, 240)),
 15487	                );
 15488	            }
 15489	        }
 15490	
 15491	        let menu_open = self.language_menu_open;
 15492	        let mut language_control = div().relative().flex_none().child(
 15493	            div()
 15494	                .id("settings-language-selector")
 15495	                .flex()
 15496	                .items_center()
 15497	                .gap(px(12.0))
 15498	                .h(px(36.0))
 15499	                .px(px(14.0))
 15500	                .rounded(px(radius::MD))
 15501	                .bg(p.alias_bg_module_platform)
 15502	                .hover(|style| style.bg(p.alias_interactive_bg_hover))
 15503	                .cursor_pointer()
 15504	                .text_size(px(14.0))
 15505	                .line_height(px(22.0))
 15506	                .text_color(p.alias_label_primary)
 15507	                .on_mouse_down(
 15508	                    MouseButton::Left,
 15509	                    cx.listener(|this, _, _, cx| {
 15510	                        this.language_menu_open = !this.language_menu_open;
 15511	                        cx.stop_propagation();
 15512	                        cx.notify();
 15513	                    }),
 15514	                )
 15515	                .child(language_label)
 15516	                .child(
 15517	                    icon("chevron-down-outline")
 15518	                        .size(16.0)
 15519	                        .color(p.alias_label_primary),
 15520	                ),
 15521	        );
 15522	        if menu_open {
 15523	            language_control = language_control.child(
 15524	                div()
 15525	                    .absolute()
 15526	                    .top(px(40.0))
 15527	                    .right(px(0.0))
 15528	                    .min_w(px(144.0))
 15529	                    .p(px(4.0))
 15530	                    .rounded(px(dsh_ui_prelude::metrics::radius::LG))
 15531	                    .bg(p.menu_surface_fill)
 15532	                    .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
 15533	                    .flex()
 15534	                    .flex_col()
 15535	                    .children(
 15536	                        [
 15537	                            Locale::Zh,
 15538	                            Locale::En,
 15539	                            Locale::Ja,
 15540	                            Locale::Es,
 15541	                            Locale::Fr,
 15542	                            Locale::De,
 15543	                            Locale::Ru,
 15544	                            Locale::Pt,
 15545	                        ]
 15546	                        .into_iter()
 15547	                        .map(|option| {
 15548	                            let selected = option == locale;
 15549	                            div()
 15550	                                .id(SharedString::from(format!(
 15551	                                    "settings-language-option-{}",
 15552	                                    option.code()
 15553	                                )))
 15554	                                .flex()
 15555	                                .items_center()
 15556	                                .gap(px(6.0))
 15557	                                .min_h(px(34.0))
 15558	                                .py(px(6.0))
 15559	                                .px(px(8.0))
 15560	                                .rounded(px(dsh_ui_prelude::metrics::radius::MD))
 15561	                                .cursor_pointer()
 15562	                                .text_size(px(13.0))
 15563	                                .line_height(px(20.0))
 15564	                                .text_color(p.alias_label_primary)
 15565	                                .hover(|style| style.bg(p.alias_interactive_bg_hover))
 15566	                                .on_mouse_down(
 15567	                                    MouseButton::Left,
 15568	                                    cx.listener(move |this, _, _, cx| {
 15569	                                        if this.settings_writable {
 15570	                                            this.select_locale(option, cx);
 15571	                                        }
 15572	                                        cx.stop_propagation();
 15573	                                    }),
 15574	                                )
 15575	                                .child(div().flex_1().min_w_0().child(option.endonym()))
 15576	                                .when(selected, |check| {
 15577	                                    check.child(
 15578	                                        icon("check-outline")
 15579	                                            .size(14.0)
 15580	                                            .color(p.alias_label_primary),
 15581	                                    )
 15582	                                })
 15583	                        }),
 15584	                    ),
 15585	            );
 15586	        }
 15587	        col = col
 15588	            .child(self.settings_row(
 15589	                language_title,
 15590	                None,
 15591	                Some(language_control.into_any_element()),
 15592	                cx,
 15593	            ))
 15594	            .child(self.appearance_row.clone())
 15595	            .child(self.font_settings_group.clone())
 15596	            .child(self.transcript_settings.clone());
 15597	
 15598	        let dev_title = settings_shell::copy(locale, "developerTools.title");
 15599	        let dev_description = settings_shell::copy(locale, "developerTools.description");
 15600	        let toggle_label = if self.developer_tools {
 15601	            cx.t(ns::COMMON, "close")
 15602	        } else {
 15603	            cx.t(ns::COMMON, "ok")
 15604	        };
 15605	        let enabled = self.developer_tools;
 15606	        col = col.child(
 15607	            self.settings_row(
 15608	                dev_title,
 15609	                Some(dev_description.into()),
 15610	                Some(
 15611	                    switch_visual(enabled, cx)
 15612	                        .id("settings-developer-tools")
 15613	                        .cursor_pointer()
 15614	                        .on_click(cx.listener(move |this, _, window, cx| {
 15615	                            this.handle_settings_gesture(
 15616	                                settings_shell::Gesture::ToggleDeveloperTools(!enabled),
 15617	                                window,
 15618	                                cx,
 15619	                            );
 15620	                        }))
 15621	                        .into_any_element(),
 15622	                ),
 15623	                cx,
 15624	            ),
 15625	        );
 15626	        let _ = toggle_label;
 15627	
 15628	        let shortcut_keys = self
 15629	            .shortcut_system
 15630	            .registry
 15631	            .catalog()
 15632	            .into_iter()
 15633	            .find(|row| row.id.0 == "shortcuts.open")
 15634	            .map_or_else(Vec::new, |row| row.keys);
 15635	        let mut shortcut_row = shortcut_ui::settings_row(
 15636	            shortcut_ui::copy_message(locale, "settings"),
 15637	            shortcut_ui::copy_message(locale, "description"),
 15638	            shortcut_ui::copy_message(locale, "view"),
 15639	            &shortcut_keys,
 15640	            p,
 15641	            cx.listener(|this, _, window, cx| this.open_shortcut_reference(window, cx)),
 15642	        );
 15643	        if !shortcut_keys.is_empty() {
 15644	            let label = shortcut_ui::copy_message(locale, "global-hint").to_owned();
 15645	            let keys = shortcut_keys.clone();
 15646	            shortcut_row = shortcut_row.tooltip(move |_, cx| {
 15647	                cx.new(|_| ShortcutTooltip {
 15648	                    label: label.clone().into(),
 15649	                    keys: keys.clone(),
 15650	                })
 15651	                .into()
 15652	            });
 15653	        }
 15654	        col = col.child(shortcut_row);
 15655	
 15656	        let link_opening = self
 15657	            .setting("ui-chat", "linkOpening")
 15658	            .and_then(Value::as_str)
 15659	            .and_then(LinkOpening::parse)
 15660	            .unwrap_or_default();
 15661	        let link_label = chat_t(
 15662	            locale,
 15663	            match link_opening {
 15664	                LinkOpening::Sidebar => "settings.links.sidebar",
 15665	                LinkOpening::NewTab => "settings.links.newTab",
 15666	            },
 15667	        );
 15668	        col = col.child(self.settings_row(
 15669	            chat_t(locale, "settings.links.title"),
 15670	            Some(chat_t(locale, "settings.links.description").into()),
 15671	            Some(self.settings_button(
 15672	                "settings-link-opening",
 15673	                link_label.into(),
 15674	                |this, _, cx| {
 15675	                    let current = this
 15676	                        .setting("ui-chat", "linkOpening")
 15677	                        .and_then(Value::as_str)
 15678	                        .and_then(LinkOpening::parse)
 15679	                        .unwrap_or_default();
 15680	                    let next = match current {
 15681	                        LinkOpening::Sidebar => LinkOpening::NewTab,
 15682	                        LinkOpening::NewTab => LinkOpening::Sidebar,
 15683	                    };
 15684	                    this.persist_setting("ui-chat", "linkOpening", json!(next.as_str()));
 15685	                    cx.notify();
 15686	                },
 15687	                cx,
 15688	            )),
 15689	            cx,
 15690	        ));
 15691	
 15692	        col = col.child(self.enter_behavior_row.clone());
 15693	
 15694	        let performance = self
 15695	            .setting("ui-chat", "performanceUsage")
 15696	            .and_then(Value::as_str)
 15697	            .and_then(PerformanceUsageMode::parse)
 15698	            .unwrap_or_default();
 15699	        let performance_label = chat_t(
 15700	            locale,
 15701	            match performance {
 15702	                PerformanceUsageMode::Compact => "settings.performance.compact",
 15703	                PerformanceUsageMode::Detailed => "settings.performance.detailed",
 15704	            },
 15705	        );
 15706	        col = col.child(self.settings_row(
 15707	            chat_t(locale, "settings.performance.title"),
 15708	            Some(chat_t(locale, "settings.performance.description").into()),
 15709	            Some(self.settings_button(
 15710	                "settings-performance-usage",
 15711	                performance_label.into(),
 15712	                |this, _, cx| {
 15713	                    let current = this
 15714	                        .setting("ui-chat", "performanceUsage")
 15715	                        .and_then(Value::as_str)
 15716	                        .and_then(PerformanceUsageMode::parse)
 15717	                        .unwrap_or_default();
 15718	                    let next = match current {
 15719	                        PerformanceUsageMode::Compact => PerformanceUsageMode::Detailed,
 15720	                        PerformanceUsageMode::Detailed => PerformanceUsageMode::Compact,
 15721	                    };
 15722	                    this.persist_setting("ui-chat", "performanceUsage", json!(next.as_str()));
 15723	                    cx.notify();
 15724	                },
 15725	                cx,
 15726	            )),
 15727	            cx,
 15728	        ));
 15729	
 15730	        // Oracle `configForms.whileServed` lifetimes: each feature row exists
 15731	        // only while the Host serves its owning settings namespace, so a
 15732	        // composition without the owner plugin shows no trace of the row.
 15733	        if self.settings_served.contains("action-cards") {
 15734	            col = col.child(
 15735	                self.settings_row(
 15736	                    action_cards_copy(locale, "settings.title")
 15737	                        .unwrap_or("Personalized recommendations"),
 15738	                    Some(
 15739	                        action_cards_copy(locale, "settings.description")
 15740	                            .unwrap_or("")
 15741	                            .into(),
 15742	                    ),
 15743	                    Some(
 15744	                        switch_visual(self.action_cards_enabled, cx)
 15745	                            .id("settings-action-cards")
 15746	                            .cursor_pointer()
 15747	                            .on_click(cx.listener(move |this, _, _, cx| {
 15748	                                let enabled = !this.action_cards_enabled;
 15749	                                this.action_cards_enabled = enabled;
 15750	                                this.persist_setting("action-cards", "enabled", json!(enabled));
 15751	                                cx.notify();
 15752	                            }))
 15753	                            .into_any_element(),
 15754	                    ),
 15755	                    cx,
 15756	                ),
 15757	            );
 15758	        }
 15759	
 15760	        if self.settings_served.contains("session-log-deepseek") {
 15761	            col = col.child(
 15762	                self.settings_row(
 15763	                    session_log_copy(locale, "title").unwrap_or("Session log"),
 15764	                    Some(session_log_copy(locale, "description").unwrap_or("").into()),
 15765	                    Some(
 15766	                        switch_visual(self.session_log_upload, cx)
 15767	                            .id("settings-session-log-upload")
 15768	                            .cursor_pointer()
 15769	                            .on_click(cx.listener(move |this, _, _, cx| {
 15770	                                let enabled = !this.session_log_upload;
 15771	                                this.session_log_upload = enabled;
 15772	                                this.persist_setting(
 15773	                                    "session-log-deepseek",
 15774	                                    "enabled",
 15775	                                    json!(enabled),
 15776	                                );
 15777	                                cx.notify();
 15778	                            }))
 15779	                            .into_any_element(),
 15780	                    ),
 15781	                    cx,
 15782	                ),
 15783	            );
 15784	        }
 15785	
 15786	        let channel_snapshot = self.settings_desktop_channel.snapshot().clone();
 15787	        col = col.child(desktop_shell::views::render_desktop_channel_row(
 15788	            &channel_snapshot,
 15789	            self.desktop_channel_menu_open,
 15790	            locale,
 15791	            &self.settings_dispatch,
 15792	            cx,
 15793	        ));
 15794	
 15795	        if let Some(version) = client_build_version() {
 15796	            col = col.child(desktop_shell::views::render_current_version_row(
 15797	                version, locale, cx,
 15798	            ));
 15799	        }
 15800	        col
 15801	    }
 15802	
 15803	    fn simple_settings_body(&self, active: &str, cx: &mut Context<Self>) -> Div {
 15804	        let locale = cx.global::<Catalog>().locale();
 15805	        let p = cx.theme().palette;
 15806	        let title: SharedString = match active {
 15807	            "account" => account_copy(locale, "signedOut")
 15808	                .unwrap_or("Not signed in")
 15809	                .into(),
 15810	            "models" => ModelsCopy::current(cx).text("title").into(),
 15811	            "agent-presets" => AgentPresetCopy::new(locale).t("sectionIntro"),
 15812	            "plugins" => plugin_copy(locale.code(), "manager.title", &[]).into(),
 15813	            _ => active.to_string().into(),
 15814	        };
 15815	        let detail: SharedString = match active {
 15816	            "account" => account_copy(locale, "profileUnavailable")
 15817	                .unwrap_or("Account details are not available yet.")
 15818	                .into(),
 15819	            "models" => ModelsCopy::current(cx).text("intro").into(),
 15820	            "agent-presets" => AgentPresetCopy::new(locale).t("sectionIntro"),
 15821	            "plugins" => plugin_copy(locale.code(), "manager.search.placeholder", &[]).into(),
 15822	            _ => "".into(),
 15823	        };
 15824	        let mut body = div().flex().flex_col().gap(px(12.0)).w_full().child(
 15825	            div()
 15826	                .text_size(px(15.0))
 15827	                .line_height(px(22.0))
 15828	                .font_weight(FontWeight::MEDIUM)
 15829	                .text_color(p.alias_label_primary)
 15830	                .child(title),
 15831	        );
 15832	        if !detail.is_empty() {
 15833	            body = body.child(
 15834	                div()
 15835	                    .text_size(px(13.0))
 15836	                    .line_height(px(20.0))
 15837	                    .text_color(p.alias_label_secondary)
 15838	                    .child(detail),
 15839	            );
 15840	        }
 15841	        if active == "plugins" {
 15842	            let preset_roster = Self::agent_preset_roster_view_state(
 15843	                &self.agent_preset_roster_controller.store.snapshot(),
 15844	            );
 15845	            let preset_copy = AgentPresetCopy::new(locale);
 15846	            let shell = cx.entity();
 15847	            let close_settings = self.settings_dispatch.clone();
 15848	            let start_creator = Rc::new(move |window: &mut Window, cx: &mut App| {
 15849	                close_settings(settings_shell::Gesture::Close, window, cx);
 15850	                let _ = shell.update(cx, |this, cx| {
 15851	                    this.start_creator_session(cx);
 15852	                });
 15853	            }) as dsh_client_ui_agent_preset::units::u154a::Action;
 15854	            let dismiss = Rc::new(|_: &mut Window, _: &mut App| {})
 15855	                as dsh_client_ui_agent_preset::units::u154a::Action;
 15856	            body = body.child(agent_preset_create_plugin_menu_item(
 15857	                &preset_roster,
 15858	                &preset_copy,
 15859	                dismiss,
 15860	                start_creator,
 15861	                cx,
 15862	            ));
 15863	            if let Some(bundles) = &self.plugin_bundles {
 15864	                if let Some(bundles) = bundles.as_array() {
 15865	                    for bundle in bundles {
 15866	                        let name = bundle.get("name").and_then(Value::as_str).unwrap_or("");
 15867	                        let description = bundle
 15868	                            .get("description")
 15869	                            .and_then(Value::as_str)
 15870	                            .or_else(|| {
 15871	                                bundle
 15872	                                    .pointer("/meta/description/english")
 15873	                                    .and_then(Value::as_str)
 15874	                            });
 15875	                        let enabled = bundle
 15876	                            .get("enabled")
 15877	                            .and_then(Value::as_bool)
 15878	                            .unwrap_or(false);
 15879	                        body =
 15880	                            body.child(
 15881	                                self.settings_row(
 15882	                                    SharedString::from(name.to_owned()),
 15883	                                    description.map(|text| SharedString::from(text.to_owned())),
 15884	                                    Some(
 15885	                                        div()
 15886	                                            .text_size(px(12.0))
 15887	                                            .text_color(if enabled {
 15888	                                                p.alias_brand_primary
 15889	                                            } else {
 15890	                                                p.alias_label_tertiary
 15891	                                            })
 15892	                                            .child(
 15893	                                                icon(if enabled {
 15894	                                                    "check-outline"
 15895	                                                } else {
 15896	                                                    "close-outline"
 15897	                                                })
 15898	                                                .size(14.0)
 15899	                                                .color(if enabled {
 15900	                                                    p.alias_brand_primary
 15901	                                                } else {
 15902	                                                    p.alias_label_tertiary
 15903	                                                }),
 15904	                                            )
 15905	                                            .into_any_element(),
 15906	                                    ),
 15907	                                    cx,
 15908	                                ),
 15909	                            );
 15910	                    }
 15911	                }
 15912	            }
 15913	        }
 15914	        if active == "agent-presets" {
 15915	            if let Some(roster) = &self.agent_presets {
 15916	                if let Some(presets) = roster.get("presets").and_then(Value::as_array) {
 15917	                    for preset in presets {
 15918	                        let id = preset.get("id").and_then(Value::as_str).unwrap_or("");
 15919	                        let copy = AgentPresetCopy::new(locale);
 15920	                        let builtin = match id {
 15921	                            "standard" => Some(copy.t("presetStandardName")),
 15922	                            "ptc" => Some(copy.t("presetPtcName")),
 15923	                            "minimal" => Some(copy.t("presetMinimalName")),
 15924	                            "cordis" => Some(copy.t("presetCordisName")),
 15925	                            _ => None,
 15926	                        };
 15927	                        let name = builtin.unwrap_or_else(|| {
 15928	                            SharedString::from(
 15929	                                preset
 15930	                                    .get("name")
 15931	                                    .and_then(Value::as_str)
 15932	                                    .unwrap_or(id)
 15933	                                    .to_owned(),
 15934	                            )
 15935	                        });
 15936	                        let description = preset
 15937	                            .get("description")
 15938	                            .and_then(Value::as_str)
 15939	                            .map(str::to_owned)
 15940	                            .unwrap_or_else(|| copy.t("noDescription").to_string());
 15941	                        let mut row = self.settings_row(name, Some(description.into()), None, cx);
 15942	                        if preset.get("broken").and_then(Value::as_str).is_some() {
 15943	                            row = row.child(
 15944	                                div()
 15945	                                    .text_size(px(12.0))
 15946	                                    .text_color(p.alias_state_error_primary)
 15947	                                    .child(copy.t("brokenBadge")),
 15948	                            );
 15949	                        }
 15950	                        body = body.child(row);
 15951	                    }
 15952	                }
 15953	            } else {
 15954	                body = body.child(
 15955	                    div()
 15956	                        .text_color(p.alias_label_secondary)
 15957	                        .child(cx.t(ns::COMMON, "loading")),
 15958	                );
 15959	            }
 15960	        }
 15961	        body
 15962	    }
 15963	
 15964	    fn agent_presets_settings_body(
 15965	        &mut self,
 15966	        window: &mut Window,
 15967	        cx: &mut Context<Self>,
 15968	    ) -> gpui::AnyElement {
 15969	        let state =
 15970	            Self::agent_preset_view_state(&self.agent_preset_section_controller.store().snapshot());
 15971	        self.agent_preset_section.update(cx, |view, cx| {
 15972	            view.update(state, self.developer_tools, window, cx);
 15973	        });
 15974	        self.agent_preset_section.clone().into_any_element()
 15975	    }
 15976	
 15977	    fn settings_section_body(
 15978	        &mut self,
 15979	        active: Option<&str>,
 15980	        window: &mut Window,
 15981	        cx: &mut Context<Self>,
 15982	    ) -> gpui::AnyElement {
 15983	        let Some(active) = active else {
 15984	            return div().into_any_element();
 15985	        };
 15986	        let registry = self.settings_sections.clone();
 15987	        registry
 15988	            .render_in_context(active, self, window, cx)
 15989	            .unwrap_or_else(|| div().into_any_element())
 15990	    }
 15991	
 15992	    fn workspace_panel(
 15993	        &self,
 15994	        width: f32,
 15995	        window: &mut Window,
 15996	        cx: &mut Context<Self>,
 15997	    ) -> impl IntoElement {
 15998	        let theme = cx.theme();
 15999	        let p = theme.palette;
 16000	        let action_button = |id: &'static str, label: &'static str, enabled: bool| {
 16001	            div()
 16002	                .id(id)
 16003	                .px(px(7.0))
 16004	                .py(px(3.0))
 16005	                .rounded(px(radius::SM))
 16006	                .bg(if enabled {
 16007	                    p.specific_selector
 16008	                } else {
 16009	                    p.alias_bg_base
 16010	                })
 16011	                .text_color(if enabled {
 16012	                    p.alias_label_primary
 16013	                } else {
 16014	                    p.alias_label_tertiary
 16015	                })
 16016	                .text_size(px(11.0))
 16017	                .line_height(px(16.0))
 16018	                .cursor_pointer()
 16019	                .child(label)
 16020	        };
 16021	        let selected = self.selected_file.is_some();
 16022	        let toolbar = div()
 16023	            .flex()
 16024	            .flex_wrap()
 16025	            .gap(px(4.0))
 16026	            .px(px(8.0))
 16027	            .pb(px(6.0))
 16028	            .child(
 16029	                action_button("workspace-new-file", "New file", true).on_click(cx.listener(
 16030	                    |this, _, window, cx| {
 16031	                        this.begin_file_operation(FileOperationKind::NewFile, window, cx)
 16032	                    },
 16033	                )),
 16034	            )
 16035	            .child(
 16036	                action_button("workspace-new-folder", "New folder", true).on_click(cx.listener(
 16037	                    |this, _, window, cx| {
 16038	                        this.begin_file_operation(FileOperationKind::NewFolder, window, cx)
 16039	                    },
 16040	                )),
 16041	            )
 16042	            .child(
 16043	                action_button("workspace-rename", "Rename", selected).on_click(cx.listener(
 16044	                    |this, _, window, cx| {
 16045	                        this.begin_file_operation(FileOperationKind::Rename, window, cx)
 16046	                    },
 16047	                )),
 16048	            )
 16049	            .child(
 16050	                action_button("workspace-delete", "Delete", selected).on_click(cx.listener(
 16051	                    |this, _, window, cx| {
 16052	                        this.begin_file_operation(FileOperationKind::Delete, window, cx)
 16053	                    },
 16054	                )),
 16055	            )
 16056	            .child(
 16057	                action_button("workspace-refresh", "Refresh", true)
 16058	                    .on_click(cx.listener(|this, _, _, cx| this.refresh_workspace(cx))),
 16059	            )
 16060	            .child(
 16061	                action_button("workspace-reveal", "Reveal", true).on_click(cx.listener(
 16062	                    |this, _, _, cx| this.spawn_open_selected(OpenTargetOperation::Reveal, cx),
 16063	                )),
 16064	            );
 16065	        let operation_editor = self.operation.as_ref().map(|operation| {
 16066	            let kind = match operation.kind {
 16067	                FileOperationKind::NewFile => "New file",
 16068	                FileOperationKind::NewFolder => "New folder",
 16069	                FileOperationKind::Rename => "Rename",
 16070	                FileOperationKind::Delete => "Delete (Enter confirms)",
 16071	            };
 16072	            div()
 16073	                .flex()
 16074	                .items_center()
 16075	                .gap(px(6.0))
 16076	                .mx(px(8.0))
 16077	                .mb(px(6.0))
 16078	                .px(px(7.0))
 16079	                .py(px(5.0))
 16080	                .rounded(px(radius::SM))
 16081	                .bg(p.specific_input_major)
 16082	                .track_focus(&self.operation_focus)
 16083	                .on_key_down(cx.listener(Self::file_operation_key))
 16084	                .on_mouse_down(
 16085	                    MouseButton::Left,
 16086	                    cx.listener(|this, _, window, _| {
 16087	                        window.focus(&this.operation_focus);
 16088	                    }),
 16089	                )
 16090	                .child(
 16091	                    div()
 16092	                        .text_size(px(11.0))
 16093	                        .text_color(p.alias_label_secondary)
 16094	                        .child(kind),
 16095	                )
 16096	                .child(
 16097	                    div()
 16098	                        .flex_1()
 16099	                        .min_w_0()
 16100	                        .text_size(px(12.0))
 16101	                        .text_color(p.alias_label_primary)
 16102	                        .child(if operation.draft.is_empty() {
 16103	                            SharedString::from("type name/path")
 16104	                        } else {
 16105	                            SharedString::from(operation.draft.clone())
 16106	                        }),
 16107	                )
 16108	        });
 16109	        let status = self
 16110	            .workspace_error
 16111	            .as_ref()
 16112	            .map(|message| (message.clone(), p.alias_state_warn_label))
 16113	            .or_else(|| {
 16114	                self.workspace_status
 16115	                    .as_ref()
 16116	                    .map(|message| (message.clone(), p.alias_label_secondary))
 16117	            })
 16118	            .map(|(message, color)| {
 16119	                div()
 16120	                    .px(px(8.0))
 16121	                    .pb(px(4.0))
 16122	                    .text_size(px(11.0))
 16123	                    .line_height(px(16.0))
 16124	                    .text_color(color)
 16125	                    .child(truncated(SharedString::from(message)))
 16126	            });
 16127	        let navigator = div()
 16128	            .flex_none()
 16129	            .h(px(250.0))
 16130	            .border_b_1()
 16131	            .border_color(p.alias_border_l2)
 16132	            .child(self.files_navigator.clone());
 16133	        let preview = div()
 16134	            .flex_1()
 16135	            .min_h_0()
 16136	            .child(self.document_preview.clone());
 16137	        let open_row = div()
 16138	            .flex_none()
 16139	            .px(px(8.0))
 16140	            .py(px(5.0))
 16141	            .border_b_1()
 16142	            .border_color(p.alias_border_l2)
 16143	            .child(self.open_target.clone());
 16144	        div()
 16145	            .flex()
 16146	            .flex_col()
 16147	            .w(px(width))
 16148	            .h_full()
 16149	            .border_l_1()
 16150	            .border_color(p.alias_border_l2)
 16151	            .bg(p.alias_bg_layer_1)
 16152	            .drag_over::<ExternalPaths>(move |style, _, _, _| {
 16153	                style.bg(p.alias_state_business_tertiary)
 16154	            })
 16155	            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
 16156	                this.import_external_paths(paths.paths(), cx)
 16157	            }))
 16158	            .child(
 16159	                div()
 16160	                    .flex()
 16161	                    .items_center()
 16162	                    .justify_between()
 16163	                    .h(px(42.0))
 16164	                    .px(px(10.0))
 16165	                    .border_b_1()
 16166	                    .border_color(p.alias_border_l2)
 16167	                    .child(
 16168	                        div()
 16169	                            .text_size(px(13.0))
 16170	                            .font_weight(FontWeight::MEDIUM)
 16171	                            .text_color(p.alias_label_primary)
 16172	                            .child(self.workspace.as_ref().map_or_else(
 16173	                                || SharedString::from("Workspace files"),
 16174	                                |workspace| SharedString::from(workspace.root_title()),
 16175	                            )),
 16176	                    )
 16177	                    .child(
 16178	                        div()
 16179	                            .id("workspace-close")
 16180	                            .cursor_pointer()
 16181	                            .px(px(5.0))
 16182	                            .text_color(p.alias_label_secondary)
 16183	                            .child("×")
 16184	                            .on_click(cx.listener(|this, _, _, cx| {
 16185	                                this.files_open = false;
 16186	                                cx.notify();
 16187	                            })),
 16188	                    ),
 16189	            )
 16190	            .child(toolbar)
 16191	            .children(operation_editor)
 16192	            .children(status)
 16193	            .child(navigator)
 16194	            .child(open_row)
 16195	            .child(preview)
 16196	            .child(
 16197	                div()
 16198	                    .flex_none()
 16199	                    .px(px(8.0))
 16200	                    .py(px(4.0))
 16201	                    .text_size(px(10.0))
 16202	                    .text_color(p.alias_label_tertiary)
 16203	                    .child(if self.workspace_truncated {
 16204	                        "Listing/search truncated; narrow the query."
 16205	                    } else {
 16206	                        "Drop files here to import them."
 16207	                    }),
 16208	            )
 16209	    }
 16210	
 16211	    fn composer(
 16212	        &mut self,
 16213	        hero: bool,
 16214	        column: f32,
 16215	        transcript: &BrowserTranscriptSnapshot,
 16216	        _window: &mut Window,
 16217	        cx: &mut Context<Self>,
 16218	    ) -> impl IntoElement {
 16219	        let performance_mode = self
 16220	            .setting("ui-chat", "performanceUsage")
 16221	            .and_then(Value::as_str)
 16222	            .and_then(PerformanceUsageMode::parse)
 16223	            .unwrap_or_default();
 16224	        if self.composer_stats_mode != performance_mode {
 16225	            self.composer_stats_mode = performance_mode;
 16226	            self.composer_stats_open = ComposerStatsOpen::default();
 16227	        }
 16228	        let locale = cx.global::<Catalog>().locale();
 16229	        let language = locale.code();
 16230	        self.ensure_command_catalog(cx);
 16231	        self.ensure_skill_catalog(cx);
 16232	        let draft = self.composer_draft_text(cx);
 16233	        let caret = self.composer.read(cx).editor().read(cx).draft().caret();
 16234	        let trigger_hit = detect_trigger(
 16235	            &draft,
 16236	            caret,
 16237	            TriggerGuard {
 16238	                tier: GuardTier::Plain,
 16239	            },
 16240	        );
 16241	        if let Some(hit) = &trigger_hit {
 16242	            self.ensure_reference_menu(hit, cx);
 16243	        } else {
 16244	            self.reference_menu.replace(None);
 16245	            self.reference_menu_highlight = 0;
 16246	            self.reference_menu_dismissed = None;
 16247	            self.reference_menu_drilled = None;
 16248	            self.command_menu_dismissed = None;
 16249	        }
 16250	        let reference_trigger_open = trigger_hit.as_ref().is_some_and(|hit| {
 16251	            hit.trigger == dsh_client_ui_input_trigger::units::u141b::TriggerChar::At
 16252	        }) && self.reference_menu.borrow().is_some();
 16253	        let command_menu_dismissed = trigger_hit.as_ref().is_some_and(|hit| {
 16254	            self.command_menu_dismissed
 16255	                .as_ref()
 16256	                .is_some_and(|(start, query)| {
 16257	                    *start == hit.span.start && hit.query.starts_with(query)
 16258	                })
 16259	        });
 16260	        let slash_trigger_open = !command_menu_dismissed
 16261	            && trigger_hit.as_ref().is_some_and(|hit| {
 16262	                hit.trigger == dsh_client_ui_input_trigger::units::u141b::TriggerChar::Slash
 16263	            })
 16264	            && self
 16265	                .runtime
 16266	                .read(cx)
 16267	                .active_session_id
 16268	                .as_ref()
 16269	                .is_some_and(|session_id| {
 16270	                    let key = session_id.as_str();
 16271	                    self.command_catalog_loading.contains(key)
 16272	                        || self.skill_catalog_loading.contains(key)
 16273	                        || self
 16274	                            .command_catalog
 16275	                            .get(key)
 16276	                            .is_some_and(|commands| !commands.is_empty())
 16277	                        || self
 16278	                            .skill_catalog
 16279	                            .get(key)
 16280	                            .is_some_and(|skills| !skills.is_empty())
 16281	                });
 16282	        let (
 16283	            projections,
 16284	            session_present,
 16285	            running,
 16286	            subagent,
 16287	            removed,
 16288	            open_state,
 16289	            pending_submissions,
 16290	            queue_len,
 16291	            pending_human_input,
 16292	            retryable_failure,
 16293	            plan_active,
 16294	            has_goal,
 16295	        ) = {
 16296	            let runtime = self.runtime.read(cx);
 16297	            let session_facts = runtime.session.as_ref().map(|session| {
 16298	                let snapshot = session.snapshot();
 16299	                let inbox = session
 16300	                    .projections
 16301	                    .get("inbox")
 16302	                    .map(|inbox| decode_inbox_projection(&inbox));
 16303	                let plan_active = session
 16304	                    .projections
 16305	                    .get("plan")
 16306	                    .and_then(|plan| {
 16307	                        let active = plan.get("active").and_then(Value::as_bool)?;
 16308	                        let pending = plan
 16309	                            .get("pending")
 16310	                            .and_then(Value::as_bool)
 16311	                            .unwrap_or(false);
 16312	                        Some(if pending { !active } else { active })
 16313	                    })
 16314	                    .unwrap_or(false);
 16315	                (
 16316	                    snapshot.running,
 16317	                    snapshot.subagent,
 16318	                    snapshot.removed,
 16319	                    Some(snapshot.open_state),
 16320	                    !snapshot.pending_submissions.is_empty(),
 16321	                    inbox.as_ref().map_or(0, |inbox| inbox.next_turn.len()),
 16322	                    inbox.as_ref().is_some_and(|inbox| {
 16323	                        inbox.next_step.iter().any(HubQueuedMessage::is_user_source)
 16324	                    }),
 16325	                    session
 16326	                        .projections
 16327	                        .get("conversationContinuation")
 16328	                        .is_some(),
 16329	                    plan_active,
 16330	                    session
 16331	                        .projections
 16332	                        .get("goal")
 16333	                        .is_some_and(|goal| !goal.is_null()),
 16334	                )
 16335	            });
 16336	            match session_facts {
 16337	                Some((
 16338	                    running,
 16339	                    subagent,
 16340	                    removed,
 16341	                    open_state,
 16342	                    submission_pending,
 16343	                    queue_len,
 16344	                    pending_human_input,
 16345	                    retryable_failure,
 16346	                    plan_active,
 16347	                    has_goal,
 16348	                )) => (
 16349	                    runtime.composer_projections,
 16350	                    true,
 16351	                    running,
 16352	                    subagent,
 16353	                    removed,
 16354	                    open_state,
 16355	                    submission_pending,
 16356	                    queue_len,
 16357	                    pending_human_input,
 16358	                    retryable_failure,
 16359	                    plan_active,
 16360	                    has_goal,
 16361	                ),
 16362	                None => (
 16363	                    runtime.composer_projections,
 16364	                    false,
 16365	                    false,
 16366	                    None,
 16367	                    false,
 16368	                    None,
 16369	                    false,
 16370	                    0,
 16371	                    false,
 16372	                    false,
 16373	                    false,
 16374	                    false,
 16375	                ),
 16376	            }
 16377	        };
 16378	        let continuable_subagent = subagent
 16379	            .as_ref()
 16380	            .is_some_and(|address| address.mode == api::SubagentMode::Continuable);
 16381	        let stats: WindowStats = projections
 16382	            .session_stats
 16383	            .map(Into::into)
 16384	            .unwrap_or_else(|| derive_stats_from_browser_rows(&transcript.rows));
 16385	        let activity = (!hero && session_present)
 16386	            .then(|| activity_pill_model(stats, performance_mode, locale))
 16387	            .flatten();
 16388	        let usage = (!hero && session_present)
 16389	            .then(|| usage_pill_model(projections.token_usage.as_ref(), performance_mode, locale))
 16390	            .flatten();
 16391	        let placeholder_key = match self.composer_placeholder_mode {
 16392	            ComposerPlaceholderMode::Hero => "placeholder.hero",
 16393	            ComposerPlaceholderMode::Session => "placeholder.default",
 16394	        };
 16395	        let command_claim = if draft.starts_with('/') {
 16396	            self.runtime
 16397	                .read(cx)
 16398	                .active_session_id
 16399	                .as_ref()
 16400	                .and_then(|session_id| self.command_catalog.get(session_id.as_str()))
 16401	                .and_then(|commands| {
 16402	                    commands.iter().find_map(|command| {
 16403	                        let input = command.input.as_ref()?;
 16404	                        let shown = if matches!(
 16405	                            command.name.as_str(),
 16406	                            "goal" | "plan" | "feedback" | "compact" | "permission" | "export"
 16407	                        ) {
 16408	                            cx.t("command", &format!("token.{}", command.name))
 16409	                                .to_string()
 16410	                        } else {
 16411	                            command.name.clone()
 16412	                        };
 16413	                        let token = format!("/{shown} ");
 16414	                        draft.starts_with(&token).then(|| CommandClaim {
 16415	                            name: command.name.clone(),
 16416	                            token,
 16417	                            hint: Some(input.hint.clone()),
 16418	                            attachments: input.attachments.then_some(true),
 16419	                        })
 16420	                    })
 16421	                })
 16422	        } else {
 16423	            None
 16424	        };
 16425	        let facts = InputBarFacts {
 16426	            live_input: session_present,
 16427	            live_keyboard: session_present,
 16428	            live_actions: session_present,
 16429	            draft: draft.clone(),
 16430	            draft_rev: 0,
 16431	            attachment_count: 0,
 16432	            queue_len,
 16433	            phase: if self.composer_submitting {
 16434	                InputPhase::Sending
 16435	            } else if command_claim.is_some() {
 16436	                InputPhase::Claimed
 16437	            } else {
 16438	                InputPhase::Plain
 16439	            },
 16440	            claim: command_claim,
 16441	            inert: !session_present,
 16442	            blocked: false,
 16443	            removed,
 16444	            running,
 16445	            retryable_failure,
 16446	            retry_available: false,
 16447	            pending_human_input,
 16448	            history_open: open_state == Some(api::OpenState::Open),
 16449	            submission_pending: pending_submissions,
 16450	            subagent: subagent.is_some(),
 16451	            continuable_subagent,
 16452	            plan_active,
 16453	            has_goal,
 16454	            command_menu_open: slash_trigger_open || reference_trigger_open,
 16455	            enter_claimed: slash_trigger_open || reference_trigger_open,
 16456	            busy_enter: busy_enter_preference(self.setting("ui-conversation", "busyEnter")),
 16457	            workspace_trigger_available: true,
 16458	            workspace_picker_open: self.workspace_picker_open,
 16459	            prompt_denied: false,
 16460	            cancel_denied: false,
 16461	            upload_denied: true,
 16462	            file_intake_available: false,
 16463	            uploads_pending: false,
 16464	            uploads_held_text: cx.t(ns::CONVERSATION, "file.stillUploading"),
 16465	            notice: None,
 16466	            toast: None,
 16467	            owner_placeholder: Some(cx.t(ns::CONVERSATION, placeholder_key)),
 16468	            session_present,
 16469	            column_width: column,
 16470	            user_width: None,
 16471	            activity_expanded: false,
 16472	            context_pressure: projections.context_pressure,
 16473	            context_breakdown: projections.context_breakdown,
 16474	        };
 16475	        let permission_current = self.permission_session_current(cx);
 16476	        self.project_permission_session_picker(derive_input_bar(&facts).locked, cx);
 16477	        let permission_seat = self.permission_session_picker.clone();
 16478	        let command_menu = if reference_trigger_open {
 16479	            self.reference_menu
 16480	                .borrow()
 16481	                .clone()
 16482	                .map(|menu| self.reference_menu_overlay(menu, cx.entity(), cx))
 16483	        } else if !command_menu_dismissed {
 16484	            trigger_hit
 16485	                .filter(|hit| {
 16486	                    hit.trigger == dsh_client_ui_input_trigger::units::u141b::TriggerChar::Slash
 16487	                })
 16488	                .and_then(|hit| {
 16489	                    let session_id = self.runtime.read(cx).active_session_id.clone()?;
 16490	                    let key = session_id.as_str();
 16491	                    let loading = self.command_catalog_loading.contains(key)
 16492	                        || self.skill_catalog_loading.contains(key);
 16493	                    let mut commands = self.command_catalog.get(key).cloned().unwrap_or_default();
 16494	                    if let Some(skills) = self.skill_catalog.get(key) {
 16495	                        for skill in skills {
 16496	                            if commands.iter().any(|command| command.name == skill.name) {
 16497	                                continue;
 16498	                            }
 16499	                            let description = if skill.model_invocable {
 16500	                                skill.description.clone()
 16501	                            } else {
 16502	                                format!(
 16503	                                    "{} · {}",
 16504	                                    skill_message(locale, SkillKey::UserOnly),
 16505	                                    skill.description
 16506	                                )
 16507	                            };
 16508	                            commands.push(NativeCommandDescriptor {
 16509	                                name: skill.name.clone(),
 16510	                                description,
 16511	                                input: Some(NativeCommandInputDescriptor {
 16512	                                    hint: String::new(),
 16513	                                    attachments: false,
 16514	                                }),
 16515	                            });
 16516	                        }
 16517	                    }
 16518	                    if !loading && commands.is_empty() {
 16519	                        return None;
 16520	                    }
 16521	                    Some(self.command_menu_overlay(hit, commands, loading, cx.entity(), cx))
 16522	                })
 16523	        } else {
 16524	            None
 16525	        };
 16526	        let command_menu = Rc::new(RefCell::new(command_menu));
 16527	        let stats_renderer = stats_pills_dock_slot_renderer(
 16528	            activity,
 16529	            usage,
 16530	            self.composer_stats_open,
 16531	            self.composer_stats_dispatch.clone(),
 16532	        );
 16533	        self.composer.update(cx, |bar, cx| {
 16534	            bar.update(
 16535	                InputBarProps {
 16536	                    facts,
 16537	                    variant: if hero {
 16538	                        InputBarVariant::Hero
 16539	                    } else {
 16540	                        InputBarVariant::Docked
 16541	                    },
 16542	                    language: language.into(),
 16543	                    render_slot: Some(Box::new(move |slot, locked, viewport, cx| {
 16544	                        if slot == InputBarSlot::Overlay && !locked {
 16545	                            if let Some(menu) = command_menu.borrow_mut().take() {
 16546	                                return Some(menu);
 16547	                            }
 16548	                        }
 16549	                        if slot == InputBarSlot::Permission && permission_current.is_some() {
 16550	                            return Some(permission_seat.clone().into_any_element());
 16551	                        }
 16552	                        stats_renderer(slot, locked, viewport, cx)
 16553	                    })),
 16554	                },
 16555	                cx,
 16556	            );
 16557	        });
 16558	        self.composer.clone()
 16559	    }
 16560	
 16561	    fn terminal_header_button(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
 16562	        let p = cx.theme().palette;
 16563	        let label = terminal_copy(cx, "title", &[]);
 16564	        div()
 16565	            .id("conversation-terminal-toggle")
 16566	            .flex()
 16567	            .items_center()
 16568	            .justify_center()
 16569	            .size(px(28.0))
 16570	            .rounded(px(radius::MD))
 16571	            .cursor_pointer()
 16572	            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 16573	            .tooltip(move |_, cx| cx.new(|_| Tooltip(label.clone())).into())
 16574	            .on_click(
 16575	                cx.listener(|this, _, window, cx| {
 16576	                    this.toggle_terminal(&ToggleTerminal, window, cx)
 16577	                }),
 16578	            )
 16579	            .child(icon("code-outline").size(16.0).color(p.alias_label_primary))
 16580	            .into_any_element()
 16581	    }
 16582	
 16583	    fn main_panel(&self, panel_id: &str, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
 16584	        match panel_id {
 16585	            "plugins" => Some(self.plugin_manager_surface.clone().into_any_element()),
 16586	            "schedules" => {
 16587	                let locale = cx.global::<Catalog>().locale();
 16588	                let copy = TaskManagerCopy::new(locale);
 16589	                let dispatch: dsh_client_ui_schedule::units::u149a::TaskManagerDispatch =
 16590	                    Rc::new(|_, _, _| {});
 16591	                let list = render_task_manager_list(
 16592	                    &[],
 16593	                    StatusFilter::All,
 16594	                    "",
 16595	                    true,
 16596	                    None,
 16597	                    false,
 16598	                    chrono::Utc::now().timestamp_millis(),
 16599	                    locale.code(),
 16600	                    "local",
 16601	                    &dispatch,
 16602	                    &copy,
 16603	                    cx,
 16604	                );
 16605	                Some(
 16606	                    div()
 16607	                        .flex()
 16608	                        .flex_1()
 16609	                        .min_w_0()
 16610	                        .h_full()
 16611	                        .bg(cx.theme().palette.alias_bg_base)
 16612	                        .child(list)
 16613	                        .into_any_element(),
 16614	                )
 16615	            }
 16616	            _ => None,
 16617	        }
 16618	    }
 16619	
 16620	    fn conversation(
 16621	        &mut self,
 16622	        column: f32,
 16623	        window: &mut Window,
 16624	        cx: &mut Context<Self>,
 16625	    ) -> impl IntoElement {
 16626	        let theme = cx.theme();
 16627	        let p = theme.palette;
 16628	        let platform = theme.platform;
 16629	        let typography = theme.typography.clone();
 16630	        let terminal_header_button = self.terminal_header_button(cx);
 16631	        let (
 16632	            snapshot,
 16633	            runtime_error,
 16634	            turn_statuses,
 16635	            turn_tail_rows,
 16636	            session_running,
 16637	            running_turn_start_ms,
 16638	            compaction_session,
 16639	            session_connected,
 16640	            session_present,
 16641	            live_session_blank,
 16642	            live_awaiting_first_turn,
 16643	            live_prompt_attempted,
 16644	            live_open_state,
 16645	            selected_session_blank,
 16646	        ) = {
 16647	            let runtime_state = self.runtime.read(cx);
 16648	            (
 16649	                runtime_state.snapshot(),
 16650	                runtime_state.error.clone(),
 16651	                runtime_state.turn_statuses.clone(),
 16652	                runtime_state.turn_tail_rows.clone(),
 16653	                runtime_state
 16654	                    .session
 16655	                    .as_ref()
 16656	                    .map(|session| session.snapshot().running)
 16657	                    .unwrap_or(false),
 16658	                runtime_state.running_turn_start_ms,
 16659	                runtime_state.active_session_id.clone(),
 16660	                runtime_state.session_client.is_some() && runtime_state.sessions.is_some(),
 16661	                runtime_state.active_session_id.is_some(),
 16662	                runtime_state
 16663	                    .session
 16664	                    .as_ref()
 16665	                    .map(|session| session.snapshot().blank),
 16666	                runtime_state
 16667	                    .session
 16668	                    .as_ref()
 16669	                    .map(|session| session.snapshot().awaiting_first_turn),
 16670	                runtime_state
 16671	                    .session
 16672	                    .as_ref()
 16673	                    .map(|session| session.snapshot().prompt_attempted),
 16674	                runtime_state
 16675	                    .session
 16676	                    .as_ref()
 16677	                    .map(|session| session.snapshot().open_state),
 16678	                runtime_state.active_session_blank,
 16679	            )
 16680	        };
 16681	        let workflow_nodes = self.central_engine.view_nodes("chat");
 16682	        let shell_phase = conversation_shell_phase(
 16683	            session_present,
 16684	            live_session_blank,
 16685	            live_awaiting_first_turn,
 16686	            live_prompt_attempted,
 16687	            session_running,
 16688	            live_open_state,
 16689	            live_open_state.is_none() && runtime_error.is_none(),
 16690	            selected_session_blank,
 16691	            !snapshot.rows.is_empty() || !workflow_nodes.is_empty(),
 16692	        );
 16693	        let blank = shell_phase == ConversationShellPhase::Hero;
 16694	        let desired_placeholder_mode = composer_placeholder_mode(
 16695	            session_present,
 16696	            live_session_blank,
 16697	            live_open_state,
 16698	            selected_session_blank,
 16699	            !snapshot.rows.is_empty(),
 16700	        );
 16701	        self.composer_placeholder_mode = desired_placeholder_mode;
 16702	        let agent_preset_session = self.sync_agent_preset_current_session(cx);
 16703	        let seat_state = Self::agent_preset_seat_view_state(
 16704	            &self.agent_preset_seat_controller.store().snapshot(),
 16705	        );
 16706	        let seat_developer_tools = *self.agent_preset_developer_tools.snapshot();
 16707	        self.agent_preset_seat.update(cx, |view, cx| {
 16708	            view.update(seat_state, seat_developer_tools, window, cx);
 16709	        });
 16710	        let agent_preset_roster = Self::agent_preset_roster_view_state(
 16711	            &self.agent_preset_roster_controller.store.snapshot(),
 16712	        );
 16713	        let agent_preset_copy = AgentPresetCopy::new(cx.global::<Catalog>().locale());
 16714	        // Whole-second running clock: one latched task per running stretch,
 16715	        // so ticks never announce themselves or multiply across renders.
 16716	        if session_running && !self.running_clock_active.get() {
 16717	            self.running_clock_active.set(true);
 16718	            let runtime = self.runtime.clone();
 16719	            cx.spawn(async move |this, cx| {
 16720	                loop {
 16721	                    gpui::Timer::after(Duration::from_millis(LIVE_RUN_CLOCK_INTERVAL_MS)).await;
 16722	                    let still_running = runtime
 16723	                        .update(cx, |runtime, _| {
 16724	                            runtime
 16725	                                .session
 16726	                                .as_ref()
 16727	                                .map(|session| session.snapshot().running)
 16728	                                .unwrap_or(false)
 16729	                        })
 16730	                        .unwrap_or(false);
 16731	                    if !still_running {
 16732	                        break;
 16733	                    }
 16734	                    if this.update(cx, |_, cx| cx.notify()).is_err() {
 16735	                        return;
 16736	                    }
 16737	                }
 16738	                let _ = this.update(cx, |this, _| {
 16739	                    this.running_clock_active.set(false);
 16740	                });
 16741	            })
 16742	            .detach();
 16743	        }
 16744	        let chat_locale = cx
 16745	            .try_global::<Catalog>()
 16746	            .map_or(Locale::En, |catalog| catalog.locale());
 16747	        let chat_language = chat_locale.code();
 16748	        let clearance = if self.sidebar_open {
 16749	            0.0
 16750	        } else {
 16751	            leading_chrome_clearance(platform, window.is_fullscreen())
 16752	        };
 16753	        let title: SharedString = snapshot
 16754	            .rows
 16755	            .iter()
 16756	            .find_map(|node| match node {
 16757	                BrowserTranscriptRow::Surface(row)
 16758	                    if row.kind == "user" || row.kind == "steering" =>
 16759	                {
 16760	                    Some(SharedString::from(content_text(&row.content)))
 16761	                }
 16762	                _ => None,
 16763	            })
 16764	            .unwrap_or_else(|| cx.t(ns::SIDEBAR, "session.new.label"));
 16765	        let header = div()
 16766	            .flex()
 16767	            .flex_none()
 16768	            .items_start()
 16769	            .w_full()
 16770	            .min_h(px(if blank { 40.0 } else { conv::HEADER_MIN_HEIGHT }))
 16771	            .pt(px(conv::HEADER_PADDING_TOP))
 16772	            .pl(px(conv::HEADER_PADDING_LEFT + clearance))
 16773	            .pr(px(conv::HEADER_PADDING_RIGHT))
 16774	            .window_drag_region()
 16775	            .when(!blank, |h| {
 16776	                let mut title_row = div()
 16777	                    .flex()
 16778	                    .items_center()
 16779	                    .gap(px(6.0))
 16780	                    .min_w_0()
 16781	                    .min_h(px(conv::TITLE_ROW_MIN_HEIGHT))
 16782	                    .child(
 16783	                        truncated(title)
 16784	                            .text_size(px(16.0))
 16785	                            .font_weight(FontWeight::MEDIUM)
 16786	                            .text_color(p.alias_label_primary),
 16787	                    );
 16788	                if let Some(label) = agent_preset_header_label(
 16789	                    agent_preset_session
 16790	                        .as_ref()
 16791	                        .and_then(|session| session.agent_preset.as_deref()),
 16792	                    &agent_preset_roster,
 16793	                    column,
 16794	                    &agent_preset_copy,
 16795	                    cx,
 16796	                ) {
 16797	                    title_row = title_row.child(label);
 16798	                }
 16799	                h.child(title_row)
 16800	            })
 16801	            .child(div().flex_1())
 16802	            .when(
 16803	                session_present && !self.terminal_sidebar.is_expanded(),
 16804	                |h| {
 16805	                    h.child(
 16806	                        icon_button("expand-right-sidebar", "panel-left-outline", 16.0, cx)
 16807	                            .on_click(cx.listener(|this, _, window, cx| {
 16808	                                this.toggle_terminal(&ToggleTerminal, window, cx)
 16809	                            })),
 16810	                    )
 16811	                },
 16812	            )
 16813	            .when(platform.has_custom_titlebar(), |h| {
 16814	                h.child(windows_caption_controls(cx))
 16815	            });
 16816	        let (workspace_choices, selected_workspace_id) = self.workspace_choice_projection(cx);
 16817	        let workspace_chip_label = selected_workspace_id.as_deref().and_then(|selected| {
 16818	            workspace_choices
 16819	                .iter()
 16820	                .find(|choice| choice.id == selected)
 16821	                .map(|choice| choice.title.clone())
 16822	        });
 16823	        let workspace_chip = render_workspace_chip(
 16824	            workspace_chip_label.as_deref(),
 16825	            self.workspace_picker_open,
 16826	            chat_language,
 16827	            &self.hero_dispatch,
 16828	            cx,
 16829	        );
 16830	        let body = if blank {
 16831	            div()
 16832	                .flex()
 16833	                .flex_1()
 16834	                .items_center()
 16835	                .justify_center()
 16836	                .min_w_0()
 16837	                .px(px(conv::HERO_PADDING_X))
 16838	                .child(
 16839	                    div()
 16840	                        .flex()
 16841	                        .flex_col()
 16842	                        .items_center()
 16843	                        .gap(px(8.0))
 16844	                        .pb(px(32.0))
 16845	                        .w_full()
 16846	                        .max_w(px(cm::card_max_width(column) + 2.0 * cm::SIDE_CLEARANCE))
 16847	                        .child(
 16848	                            div()
 16849	                                .flex()
 16850	                                .flex_wrap()
 16851	                                .items_center()
 16852	                                .justify_center()
 16853	                                .gap(px(conv::HERO_HEADLINE_GAP))
 16854	                                .text_size(px(conv::HERO_HEADLINE_SIZE))
 16855	                                .line_height(px(conv::HERO_HEADLINE_LINE_HEIGHT))
 16856	                                .font_weight(FontWeight(conv::HERO_HEADLINE_WEIGHT))
 16857	                                .text_color(p.alias_label_primary)
 16858	                                .child(FishLogo::new(34.0))
 16859	                                .child(
 16860	                                    div()
 16861	                                        .flex()
 16862	                                        .items_center()
 16863	                                        .gap(px(conv::HERO_TITLE_GAP))
 16864	                                        .child(cx.t(ns::CONVERSATION, "hero.headline"))
 16865	                                        .child(
 16866	                                            div()
 16867	                                                .mt(px(2.0))
 16868	                                                .pt(px(1.0))
 16869	                                                .px(px(7.0))
 16870	                                                .border(px(0.5))
 16871	                                                .border_color(p.alias_interactive_bg_hover)
 16872	                                                .rounded(px(radius::PILL))
 16873	                                                .bg(p.alias_state_business_tertiary)
 16874	                                                .text_color(p.alias_label_primary_bluish)
 16875	                                                .font_family(typography.code_family.clone())
 16876	                                                .text_size(px(12.0))
 16877	                                                .line_height(px(18.0))
 16878	                                                .font_weight(FontWeight::MEDIUM)
 16879	                                                .whitespace_nowrap()
 16880	                                                .child(cx.t(ns::CONVERSATION, "hero.preview")),
 16881	                                        ),
 16882	                                ),
 16883	                        )
 16884	                        .child(
 16885	                            div()
 16886	                                .relative()
 16887	                                .flex()
 16888	                                .items_center()
 16889	                                .gap(px(2.0))
 16890	                                .w_full()
 16891	                                .mt(px(4.0))
 16892	                                .pl(px(20.0))
 16893	                                .pr(px(16.0))
 16894	                                .child(workspace_chip)
 16895	                                .when_some(self.workspace_picker.clone(), |row, picker| {
 16896	                                    row.child(
 16897	                                        div().absolute().top(px(30.0)).left(px(20.0)).child(picker),
 16898	                                    )
 16899	                                }),
 16900	                        )
 16901	                        .child(self.agent_preset_seat.clone())
 16902	                        .child(self.composer(true, column, &snapshot, window, cx)),
 16903	                )
 16904	                .into_any_element()
 16905	        } else {
 16906	            let width = conv::chat_content_width(column);
 16907	            let mut terminal_rows =
 16908	                completed_turn_rows(&turn_statuses, &snapshot.turn_facts, chat_locale);
 16909	            let mut turn_ranges = Vec::new();
 16910	            for row in &mut terminal_rows {
 16911	                if let Row::TurnStatus { seq, .. } = row {
 16912	                    *seq = seq.saturating_mul(1024).saturating_sub(1);
 16913	                }
 16914	            }
 16915	            let latest_completed_turn_start = turn_statuses
 16916	                .iter()
 16917	                .filter_map(|turn| turn.process_seq.or(turn.start_seq))
 16918	                .max()
 16919	                .map(|start| start.saturating_mul(1024).saturating_sub(1));
 16920	            for turn in &turn_statuses {
 16921	                if let Some(start) = turn.start_seq {
 16922	                    let control = turn.process_seq.unwrap_or(start);
 16923	                    turn_ranges.push((
 16924	                        start.saturating_mul(1024),
 16925	                        turn.seq.saturating_mul(1024),
 16926	                        control.saturating_mul(1024).saturating_sub(1),
 16927	                    ));
 16928	                }
 16929	            }
 16930	            let browser_rows = browser_rows_tail_within(
 16931	                &snapshot,
 16932	                chat_language,
 16933	                self.transcript_limits.max_item_bytes,
 16934	                self.transcript_limits.max_items,
 16935	                self.transcript_limits.max_bytes,
 16936	            );
 16937	            let mut base_rows = browser_rows;
 16938	            base_rows.extend(terminal_rows);
 16939	            base_rows.sort_by_key(Row::seq);
 16940	            if !turn_ranges.is_empty() {
 16941	                let session_prefix = compaction_session
 16942	                    .as_ref()
 16943	                    .map(|session| session.as_str().to_owned())
 16944	                    .unwrap_or_else(|| "offline".to_owned());
 16945	                let open_rows = self.process_open_rows.borrow();
 16946	                base_rows.retain(|row| {
 16947	                    let process = matches!(
 16948	                        row,
 16949	                        Row::Reasoning { .. } | Row::Tool { .. } | Row::Process { .. }
 16950	                    );
 16951	                    if !process {
 16952	                        return true;
 16953	                    }
 16954	                    let seq = row.seq();
 16955	                    turn_ranges.iter().all(|(start, end, control)| {
 16956	                        if seq < *start || seq >= *end {
 16957	                            return true;
 16958	                        }
 16959	                        {
 16960	                            let key = format!("{session_prefix}:turn:{control}");
 16961	                            let manually_toggled = open_rows.contains(&key);
 16962	                            let default_open = latest_completed_turn_start == Some(*control);
 16963	                            if manually_toggled {
 16964	                                !default_open
 16965	                            } else {
 16966	                                default_open
 16967	                            }
 16968	                        }
 16969	                    })
 16970	                });
 16971	            }
 16972	            let mut transcript_rows = merge_turn_tail_rows(base_rows, turn_tail_rows);
 16973	            if live_open_state == Some(api::OpenState::Loading)
 16974	                || (shell_phase == ConversationShellPhase::Settling && live_open_state.is_none())
 16975	            {
 16976	                transcript_rows.insert(
 16977	                    0,
 16978	                    Row::Notice {
 16979	                        seq: 0,
 16980	                        text: chat_t(chat_locale, "chat.loadingHistory"),
 16981	                    },
 16982	                );
 16983	            }
 16984	            if session_running || running_turn_start_ms.is_some() {
 16985	                transcript_rows.push(Row::RunningStatus {
 16986	                    start_time_ms: running_turn_start_ms,
 16987	                    now_ms: chrono::Utc::now().timestamp_millis(),
 16988	                    holding: !session_running && running_turn_start_ms.is_some(),
 16989	                });
 16990	            }
 16991	            retain_rows_tail_within(
 16992	                &mut transcript_rows,
 16993	                self.transcript_limits.max_items,
 16994	                self.transcript_limits.max_bytes,
 16995	            );
 16996	            let transcript_session_key_for_skills = compaction_session
 16997	                .as_ref()
 16998	                .map(|session| session.as_str().to_owned())
 16999	                .unwrap_or_else(|| "offline".to_owned());
 17000	            let mut active_skill_keys = BTreeSet::new();
 17001	            let mut skill_row_entities = Vec::with_capacity(transcript_rows.len());
 17002	            for row in &transcript_rows {
 17003	                let mut item = None;
 17004	                if let Row::Tool {
 17005	                    call_id,
 17006	                    name,
 17007	                    depth,
 17008	                    ..
 17009	                } = row
 17010	                {
 17011	                    if name == "skill" {
 17012	                        if let Some(call) = skill_call_from_tool_row(row) {
 17013	                            let key = format!("{transcript_session_key_for_skills}:{call_id}");
 17014	                            active_skill_keys.insert(key.clone());
 17015	                            let entity = if let Some(existing) = self.skill_rows.get(&key).cloned()
 17016	                            {
 17017	                                let _ = existing.update(cx, |skill_row, cx| {
 17018	                                    skill_row.update(&call, None, cx);
 17019	                                });
 17020	                                existing
 17021	                            } else {
 17022	                                let entity = cx.new(|cx| SkillRow::new(&call, None, cx));
 17023	                                self.skill_rows.insert(key, entity.clone());
 17024	                                entity
 17025	                            };
 17026	                            item = Some((entity, *depth));
 17027	                        }
 17028	                    }
 17029	                }
 17030	                skill_row_entities.push(item);
 17031	            }
 17032	            self.skill_rows
 17033	                .retain(|key, _| active_skill_keys.contains(key));
 17034	            let compaction_available = session_connected && compaction_session.is_some();
 17035	            if let Some(session) = compaction_session.as_ref() {
 17036	                let prefix = format!("{}:", session.as_str());
 17037	                let mut retired = Vec::new();
 17038	                {
 17039	                    let mut states = self.compaction_interactions.borrow_mut();
 17040	                    for (row_seq, state) in states.iter_mut() {
 17041	                        if !state.identity.starts_with(&prefix)
 17042	                            && let Some(epoch) = state.cancel()
 17043	                        {
 17044	                            retired.push((*row_seq, epoch));
 17045	                        }
 17046	                    }
 17047	                    states.retain(|_, state| state.identity.starts_with(&prefix));
 17048	                }
 17049	                if !retired.is_empty() {
 17050	                    let mut cancellations = self.compaction_cancellations.borrow_mut();
 17051	                    for key in retired {
 17052	                        if let Some(cancellation) = cancellations.remove(&key) {
 17053	                            cancellation.cancel();
 17054	                        }
 17055	                    }
 17056	                }
 17057	            }
 17058	            let shell_weak = cx.weak_entity();
 17059	            let mut compaction_bindings: Vec<Option<CompactionRowBinding>> = Vec::new();
 17060	            for row in &transcript_rows {
 17061	                let Row::Compaction {
 17062	                    seq,
 17063	                    summary_event_seq,
 17064	                    ..
 17065	                } = row
 17066	                else {
 17067	                    compaction_bindings.push(None);
 17068	                    continue;
 17069	                };
 17070	                let available = compaction_available && summary_event_seq.is_some();
 17071	                let identity = format!(
 17072	                    "{}:{seq}:{}",
 17073	                    compaction_session
 17074	                        .as_ref()
 17075	                        .map(|session| session.as_str())
 17076	                        .unwrap_or("offline"),
 17077	                    summary_event_seq
 17078	                        .map(|summary_seq| summary_seq.to_string())
 17079	                        .unwrap_or_else(|| "none".into())
 17080	                );
 17081	                let interaction = {
 17082	                    let mut states = self.compaction_interactions.borrow_mut();
 17083	                    while states.len() >= 128 && !states.contains_key(seq) {
 17084	                        let Some(oldest) = states.keys().next().copied() else {
 17085	                            break;
 17086	                        };
 17087	                        states.remove(&oldest);
 17088	                    }
 17089	                    let state = states
 17090	                        .entry(*seq)
 17091	                        .or_insert_with(|| CompactionInteractionState::new(identity.clone()));
 17092	                    if let Some(retired) = state.reset_identity(identity) {
 17093	                        if let Some(cancellation) = self
 17094	                            .compaction_cancellations
 17095	                            .borrow_mut()
 17096	                            .remove(&(*seq, retired))
 17097	                        {
 17098	                            cancellation.cancel();
 17099	                        }
 17100	                    }
 17101	                    state.clone()
 17102	                };
 17103	                let open = if let (true, Some(summary_seq)) = (available, *summary_event_seq) {
 17104	                    let weak = shell_weak.clone();
 17105	                    let row_seq = *seq;
 17106	                    std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
 17107	                        let _ = weak.update(cx, |this, cx| {
 17108	                            this.open_compaction(row_seq, summary_seq, cx);
 17109	                        });
 17110	                    })
 17111	                        as dsh_client_ui_chat::units::u116b::controls::RowCallback
 17112	                } else {
 17113	                    std::rc::Rc::new(|_: &mut Window, _: &mut App| {})
 17114	                        as dsh_client_ui_chat::units::u116b::controls::RowCallback
 17115	                };
 17116	                compaction_bindings.push(Some(CompactionRowBinding {
 17117	                    available,
 17118	                    interaction,
 17119	                    open,
 17120	                }));
 17121	            }
 17122	            if let Some(error) = runtime_error {
 17123	                transcript_rows.push(Row::Error {
 17124	                    seq: 0,
 17125	                    text: error,
 17126	                });
 17127	                compaction_bindings.push(None);
 17128	            }
 17129	            let workflow_rows: Vec<_> = workflow_nodes
 17130	                .iter()
 17131	                .filter_map(|node| self.workflow_panels.get(&node.key).cloned())
 17132	                .collect();
 17133	            let chat_row_count = transcript_rows.len();
 17134	            let workflow_row_count = workflow_rows.len();
 17135	            // The session-level running indicator is already the final
 17136	            // transcript row above, so it participates in tail retention and
 17137	            // memory budgeting. Do not add a second copy outside that window.
 17138	            let row_count = chat_row_count + workflow_row_count;
 17139	            if self.transcript_list.item_count() != row_count {
 17140	                self.transcript_list.reset(row_count);
 17141	            }
 17142	            let detailed_usage = self
 17143	                .setting("ui-chat", "performanceUsage")
 17144	                .and_then(Value::as_str)
 17145	                .and_then(PerformanceUsageMode::parse)
 17146	                .unwrap_or_default()
 17147	                == PerformanceUsageMode::Detailed;
 17148	            let usage_open_turns = self.usage_open_turns.clone();
 17149	            let copied_turn = self.copied_turn.map(|(turn, _)| turn);
 17150	            let shell_entity = cx.entity();
 17151	            let transcript_session_key = compaction_session
 17152	                .as_ref()
 17153	                .map(|session| session.as_str().to_owned())
 17154	                .unwrap_or_else(|| "offline".to_owned());
 17155	            let now_ms = chrono::Utc::now().timestamp_millis();
 17156	            let latest_tail_turn = transcript_rows
 17157	                .iter()
 17158	                .filter_map(|row| match row {
 17159	                    Row::TurnTail { data, .. } => Some(data.turn),
 17160	                    _ => None,
 17161	                })
 17162	                .max();
 17163	            let transcript_list = gpui::list(self.transcript_list.clone(), move |index, _, cx| {
 17164	                let turn_tail_interaction;
 17165	                let system_prompt_interaction;
 17166	                let process_interaction;
 17167	                let row = if index < chat_row_count {
 17168	                    if let Row::SystemPrompt { seq, .. } = &transcript_rows[index] {
 17169	                        let key = format!("{transcript_session_key}:{seq}");
 17170	                        let open = shell_entity
 17171	                            .read(cx)
 17172	                            .system_prompt_open_rows
 17173	                            .borrow()
 17174	                            .contains(&key);
 17175	                        let entity = shell_entity.clone();
 17176	                        let toggle = Rc::new(move |_: &mut Window, cx: &mut App| {
 17177	                            let _ = entity.update(cx, |this, cx| {
 17178	                                let mut rows = this.system_prompt_open_rows.borrow_mut();
 17179	                                if !rows.insert(key.clone()) {
 17180	                                    rows.remove(&key);
 17181	                                }
 17182	                                while rows.len() > 128 {
 17183	                                    let Some(oldest) = rows.iter().next().cloned() else {
 17184	                                        break;
 17185	                                    };
 17186	                                    rows.remove(&oldest);
 17187	                                }
 17188	                                drop(rows);
 17189	                                cx.notify();
 17190	                            });
 17191	                        })
 17192	                            as dsh_client_ui_chat::units::u116b::controls::RowCallback;
 17193	                        system_prompt_interaction = Some(SystemPromptInteraction { open, toggle });
 17194	                    } else {
 17195	                        system_prompt_interaction = None;
 17196	                    }
 17197	                    let process_key = match &transcript_rows[index] {
 17198	                        Row::Reasoning { seq, .. } => Some(format!("reasoning:{seq}")),
 17199	                        Row::Tool { seq, call_id, .. } => Some(format!("tool:{seq}:{call_id}")),
 17200	                        Row::TurnStatus { seq, .. } => Some(format!("turn:{seq}")),
 17201	                        _ => None,
 17202	                    };
 17203	                    if let Some(identity) = process_key {
 17204	                        let key = format!("{transcript_session_key}:{identity}");
 17205	                        let manually_toggled = shell_entity
 17206	                            .read(cx)
 17207	                            .process_open_rows
 17208	                            .borrow()
 17209	                            .contains(&key);
 17210	                        let default_open = matches!(&transcript_rows[index], Row::TurnStatus { seq, .. } if latest_completed_turn_start == Some(*seq));
 17211	                        let open = if matches!(&transcript_rows[index], Row::TurnStatus { .. }) {
 17212	                            if manually_toggled {
 17213	                                !default_open
 17214	                            } else {
 17215	                                default_open
 17216	                            }
 17217	                        } else {
 17218	                            manually_toggled
 17219	                        };
 17220	                        let entity = shell_entity.clone();
 17221	                        let toggle = Rc::new(move |_: &mut Window, cx: &mut App| {
 17222	                            let _ = entity.update(cx, |this, cx| {
 17223	                                let mut rows = this.process_open_rows.borrow_mut();
 17224	                                if let Some(index) = rows.iter().position(|row| row == &key) {
 17225	                                    rows.remove(index);
 17226	                                } else {
 17227	                                    rows.push_back(key.clone());
 17228	                                }
 17229	                                while rows.len() > 128 {
 17230	                                    rows.pop_front();
 17231	                                }
 17232	                                drop(rows);
 17233	                                cx.notify();
 17234	                            });
 17235	                        })
 17236	                            as dsh_client_ui_chat::units::u116b::controls::RowCallback;
 17237	                        process_interaction = Some(ProcessRowInteraction { open, toggle });
 17238	                    } else {
 17239	                        process_interaction = None;
 17240	                    }
 17241	                    if let Row::TurnTail {
 17242	                        data,
 17243	                        has_later_chat_node,
 17244	                        ..
 17245	                    } = &transcript_rows[index]
 17246	                    {
 17247	                        let turn = data.turn;
 17248	                        let at_seq = data.seq;
 17249	                        let parent_message_id = data
 17250	                            .closing
 17251	                            .as_ref()
 17252	                            .and_then(|closing| closing.final_node.as_ref())
 17253	                            .and_then(|final_node| final_node.message_id.clone());
 17254	                        let copy_text = data
 17255	                            .closing
 17256	                            .as_ref()
 17257	                            .map(|closing| {
 17258	                                dsh_client_ui_chat::units::u116b::turn_tail::assistant_text(
 17259	                                    &closing.blocks,
 17260	                                )
 17261	                            })
 17262	                            .unwrap_or_default();
 17263	                        let copy_action = {
 17264	                            let entity = shell_entity.clone();
 17265	                            Rc::new(move |_window: &mut Window, cx: &mut App| {
 17266	                                cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
 17267	                                let mut epoch = 0_u64;
 17268	                                let _ = entity.update(cx, |this, cx| {
 17269	                                    epoch = this
 17270	                                        .copied_turn
 17271	                                        .map(|(_, epoch)| epoch.wrapping_add(1))
 17272	                                        .unwrap_or(0);
 17273	                                    this.copied_turn = Some((turn, epoch));
 17274	                                    cx.notify();
 17275	                                });
 17276	                                let entity = entity.clone();
 17277	                                cx.spawn(async move |cx| {
 17278	                                    Timer::after(Duration::from_secs(1)).await;
 17279	                                    let _ = entity.update(cx, |this, cx| {
 17280	                                        if this.copied_turn == Some((turn, epoch)) {
 17281	                                            this.copied_turn = None;
 17282	                                            cx.notify();
 17283	                                        }
 17284	                                    });
 17285	                                })
 17286	                                .detach();
 17287	                            })
 17288	                                as dsh_client_ui_chat::units::u116b::controls::RowCallback
 17289	                        };
 17290	                        let usage_toggle = {
 17291	                            let entity = shell_entity.clone();
 17292	                            Rc::new(move |_window: &mut Window, cx: &mut App| {
 17293	                                let _ = entity.update(cx, |this, cx| {
 17294	                                    if !this.usage_open_turns.insert(turn) {
 17295	                                        this.usage_open_turns.remove(&turn);
 17296	                                    }
 17297	                                    if this.usage_open_turns.len() > MAX_RESIDENT_TURN_TAILS
 17298	                                        && let Some(oldest) =
 17299	                                            this.usage_open_turns.iter().next().copied()
 17300	                                    {
 17301	                                        this.usage_open_turns.remove(&oldest);
 17302	                                    }
 17303	                                    cx.notify();
 17304	                                });
 17305	                            })
 17306	                                as dsh_client_ui_chat::units::u116b::controls::RowCallback
 17307	                        };
 17308	                        let branch_action = {
 17309	                            let entity = shell_entity.clone();
 17310	                            Rc::new(move |_window: &mut Window, cx: &mut App| {
 17311	                                let _ = entity.update(cx, |this, cx| {
 17312	                                    this.branch_turn_at(at_seq, parent_message_id.clone(), cx);
 17313	                                });
 17314	                            })
 17315	                                as dsh_client_ui_chat::units::u116b::controls::RowCallback
 17316	                        };
 17317	                        turn_tail_interaction = Some(TurnTailInteraction {
 17318	                            view: dsh_client_ui_chat::units::u116b::turn_tail::TurnTailViewModel {
 17319	                                detailed_usage,
 17320	                                fork_allowed: session_connected,
 17321	                                has_later_chat_node: *has_later_chat_node,
 17322	                                ends_with_response: latest_tail_turn == Some(turn)
 17323	                                    && data.closing.is_some(),
 17324	                                usage_open: usage_open_turns.contains(&turn),
 17325	                                copied: copied_turn == Some(turn),
 17326	                                now_ms,
 17327	                            },
 17328	                            copy_action,
 17329	                            branch_action,
 17330	                            usage_toggle,
 17331	                            locale: chat_locale,
 17332	                        });
 17333	                    } else {
 17334	                        turn_tail_interaction = None;
 17335	                    }
 17336	                    if let Some((skill_entity, depth)) =
 17337	                        skill_row_entities.get(index).cloned().flatten()
 17338	                    {
 17339	                        div()
 17340	                            .pl(px((depth as f32) * 16.0))
 17341	                            .child(skill_entity)
 17342	                            .into_any_element()
 17343	                    } else {
 17344	                        render_row_with_interactions(
 17345	                            &transcript_rows[index],
 17346	                            compaction_bindings[index].as_ref(),
 17347	                            turn_tail_interaction.as_ref(),
 17348	                            system_prompt_interaction.as_ref(),
 17349	                            process_interaction.as_ref(),
 17350	                            cx,
 17351	                        )
 17352	                    }
 17353	                } else if index - chat_row_count < workflow_row_count {
 17354	                    div()
 17355	                        .flex()
 17356	                        .flex_col()
 17357	                        .w_full()
 17358	                        .child(workflow_rows[index - chat_row_count].clone())
 17359	                        .into_any_element()
 17360	                } else {
 17361	                    div().into_any_element()
 17362	                };
 17363	                div()
 17364	                    .flex()
 17365	                    .justify_center()
 17366	                    .w_full()
 17367	                    .pt(px(if index == 0 { 16.0 } else { 8.0 }))
 17368	                    .pb(px(if index + 1 == row_count { 16.0 } else { 8.0 }))
 17369	                    .child(
 17370	                        div()
 17371	                            .flex()
 17372	                            .flex_col()
 17373	                            .w(px(width))
 17374	                            .max_w(relative(1.0))
 17375	                            .child(row),
 17376	                    )
 17377	                    .into_any_element()
 17378	            })
 17379	            .w_full()
 17380	            .h_full();
 17381	            div()
 17382	                .flex()
 17383	                .flex_col()
 17384	                .flex_1()
 17385	                .min_h_0()
 17386	                .child(list_scroll_area(
 17387	                    &self.transcript_list,
 17388	                    Elevation::L1,
 17389	                    transcript_list,
 17390	                    cx,
 17391	                ))
 17392	                .child(
 17393	                    div()
 17394	                        .when(shell_phase == ConversationShellPhase::Settling, |seat| {
 17395	                            seat.invisible()
 17396	                        })
 17397	                        .child(self.composer(false, column, &snapshot, window, cx)),
 17398	                )
 17399	                .into_any_element()
 17400	        };
 17401	        div()
 17402	            .flex()
 17403	            .flex_col()
 17404	            .flex_none()
 17405	            .w(px(column))
 17406	            .min_w_0()
 17407	            .h_full()
 17408	            .bg(p.alias_bg_base)
 17409	            .font_family(typography.text_family.clone())
 17410	            .debug_selector(|| "conversation-column".into())
 17411	            .child(header)
 17412	            .child(body)
 17413	    }
 17414	}
 17415	
 17416	impl Render for HarnessShell {
 17417	    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
 17418	        self.sync_shortcut_catalog_locale(cx);
 17419	        self.sync_shortcut_reference(window, cx);
 17420	        if self.workspace_dirty {
 17421	            self.workspace_dirty = false;
 17422	            let snapshot = self.workspace_snapshot.clone();
 17423	            self.workspace_browser.update(cx, |browser, cx| {
 17424	                browser.replace_snapshot(snapshot, cx);
 17425	            });
 17426	        }
 17427	        let remote_session_id = {
 17428	            let runtime = self.runtime.read(cx);
 17429	            runtime
 17430	                .session_runtime
 17431	                .as_ref()
 17432	                .map(|owner| owner.reference.session_id().clone())
 17433	        };
 17434	        if let Some(session_id) = remote_session_id {
 17435	            if self.session_id.0 != session_id.as_str() {
 17436	                self.session_id = SessionId(session_id.as_str().to_owned());
 17437	                self.workflow_panels.clear();
 17438	                // The oracle remounts dock pills per session, so an open
 17439	                // statistics dialog never survives a session switch.
 17440	                self.composer_stats_open = ComposerStatsOpen::default();
 17441	                self.usage_open_turns.clear();
 17442	                self.copied_turn = None;
 17443	            }
 17444	            if self.right_sidebar.read(cx).controller.session_id != session_id.as_str() {
 17445	                self.right_sidebar.update(cx, |view, cx| {
 17446	                    view.controller.session_id = session_id.as_str().to_owned();
 17447	                    cx.notify();
 17448	                });
 17449	            }
 17450	        }
 17451	        self.sync_terminal_session();
 17452	        let _ = self.ensure_terminal_service(cx);
 17453	        self.ensure_terminal_watch();
 17454	        self.sync_workspace_sessions(cx);
 17455	        self.sync_workflow_panels(window, cx);
 17456	        self.coordinate_settings_onboarding(window, cx);
 17457	        self.start_terminal_pump(cx);
 17458	        let viewport = f32::from(window.viewport_size().width);
 17459	        if layout::should_auto_collapse(self.last_viewport, viewport) {
 17460	            self.sidebar_open = false;
 17461	        }
 17462	        self.last_viewport = viewport;
 17463	        let presentation = SidebarPresentation::for_viewport(viewport);
 17464	        let drawer = presentation == SidebarPresentation::Drawer;
 17465	        let requested = if self.sidebar_open && !drawer {
 17466	            self.sidebar_width
 17467	        } else {
 17468	            0.0
 17469	        };
 17470	        let collapsed = if drawer {
 17471	            0.0
 17472	        } else {
 17473	            layout::SIDEBAR_COLLAPSED
 17474	        };
 17475	        let session_present = self.runtime.read(cx).active_session_id.is_some();
 17476	        let (right_sidebar_requested, right_fullscreen) = {
 17477	            let controller = &self.right_sidebar.read(cx).controller;
 17478	            let expanded = session_present && controller.is_expanded();
 17479	            (
 17480	                if expanded {
 17481	                    controller.layout.width
 17482	                } else {
 17483	                    0.0
 17484	                },
 17485	                expanded && (controller.layout.fullscreen || viewport < 768.0),
 17486	            )
 17487	        };
 17488	        let terminal_expanded = session_present && self.terminal_sidebar.is_expanded();
 17489	        let terminal_fullscreen =
 17490	            terminal_expanded && (self.terminal_sidebar.layout.fullscreen || viewport < 768.0);
 17491	        let terminal_requested = if terminal_expanded {
 17492	            if self.terminal_sidebar.layout.width_customized {
 17493	                self.terminal_sidebar.layout.width
 17494	            } else {
 17495	                layout::RIGHTBAR_MIN.max((viewport * layout::RIGHTBAR_DEFAULT_RATIO).round())
 17496	            }
 17497	        } else {
 17498	            0.0
 17499	        };
 17500	        // Workspace files are hosted in the unified right dock, so they do not
 17501	        // allocate a separate right-panel track here.
 17502	        let rightbar = right_sidebar_requested + terminal_requested;
 17503	        let columns = layout::compute_columns(viewport, requested, rightbar, collapsed, false);
 17504	        let [right_sidebar_width, terminal_width, _] = scaled_right_panel_widths(
 17505	            [right_sidebar_requested, terminal_requested, 0.0],
 17506	            columns.rightbar,
 17507	        );
 17508	        let terminal_draw_width = if terminal_fullscreen {
 17509	            viewport + 1.0
 17510	        } else {
 17511	            terminal_width
 17512	        };
 17513	        self.right_sidebar.update(cx, |view, _| {
 17514	            view.set_rendered_width((right_sidebar_requested > 0.0).then_some(right_sidebar_width));
 17515	        });
 17516	        let theme = cx.theme();
 17517	        let p = theme.palette;
 17518	        let background = theme.window_background();
 17519	        let mut root = div()
 17520	            .id("harness-shell")
 17521	            .relative()
 17522	            .flex()
 17523	            .size_full()
 17524	            .bg(background)
 17525	            .key_context("HarnessShell")
 17526	            .on_action(cx.listener(Self::toggle_sidebar))
 17527	            .on_action(cx.listener(Self::new_session))
 17528	            .on_action(cx.listener(Self::close_drawer))
 17529	            .on_action(cx.listener(Self::toggle_terminal))
 17530	            .on_action(cx.listener(Self::new_terminal))
 17531	            .on_action(cx.listener(Self::toggle_files))
 17532	            .on_action(cx.listener(Self::open_settings))
 17533	            .on_action(cx.listener(|_, _: &FocusNext, window, _| window.focus_next()))
 17534	            .on_action(cx.listener(|_, _: &FocusPrevious, window, _| window.focus_prev()))
 17535	            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
 17536	                if InputModality::set(cx, InputModality::Keyboard) {
 17537	                    cx.notify();
 17538	                }
 17539	                if !this.settings_writable {
 17540	                    return;
 17541	                }
 17542	                let modifiers = event.keystroke.modifiers;
 17543	                if modifiers.function {
 17544	                    return;
 17545	                }
 17546	                let code = match event.keystroke.key.as_str() {
 17547	                    "=" => "Equal",
 17548	                    "-" => "Minus",
 17549	                    _ => return,
 17550	                };
 17551	                let gesture = FontSizeGesture {
 17552	                    code,
 17553	                    control: modifiers.control,
 17554	                    alt: modifiers.alt,
 17555	                    shift: modifiers.shift,
 17556	                    meta: modifiers.platform,
 17557	                    repeat: event.is_held,
 17558	                    region_terminal: this.terminal_focus.is_focused(window),
 17559	                    ..FontSizeGesture::default()
 17560	                };
 17561	                let Some(delta) = match_font_size_gesture(&gesture, cfg!(target_os = "macos"))
 17562	                else {
 17563	                    return;
 17564	                };
 17565	                this.theme_runtime.adjust_font_sizes(delta);
 17566	                this.theme_rows_changed(cx);
 17567	                cx.stop_propagation();
 17568	            }))
 17569	            .capture_key_down(cx.listener(Self::shortcut_key_down))
 17570	            .on_key_down(cx.listener(Self::escape_key_down))
 17571	            .capture_key_up(cx.listener(Self::shortcut_key_up))
 17572	            .capture_any_mouse_down(cx.listener(|_, _, _, cx| {
 17573	                if InputModality::set(cx, InputModality::Pointer) {
 17574	                    cx.notify();
 17575	                }
 17576	            }))
 17577	            .on_mouse_down(
 17578	                MouseButton::Left,
 17579	                cx.listener(|this, _, _, cx| {
 17580	                    if InputModality::set(cx, InputModality::Pointer) {
 17581	                        cx.notify();
 17582	                    }
 17583	                    if this.language_menu_open {
 17584	                        this.language_menu_open = false;
 17585	                        cx.notify();
 17586	                    }
 17587	                }),
 17588	            )
 17589	            .on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()))
 17590	            .on_mouse_up(
 17591	                MouseButton::Left,
 17592	                cx.listener(|this, event: &MouseUpEvent, window, cx| {
 17593	                    this.sidebar_drag = None;
 17594	                    this.right_split_drag = None;
 17595	                    this.right_float_drag = None;
 17596	                    if let Some(drag) = this.right_tab_drag.take() {
 17597	                        let x = f32::from(event.position.x);
 17598	                        let y = f32::from(event.position.y);
 17599	                        let moved = (x - drag.origin_x).abs() + (y - drag.origin_y).abs();
 17600	                        if moved >= 6.0 {
 17601	                            let viewport = f32::from(window.viewport_size().width);
 17602	                            let terminal_width = if this.terminal_sidebar.layout.fullscreen {
 17603	                                viewport + 1.0
 17604	                            } else {
 17605	                                this.terminal_sidebar.layout.width
 17606	                            };
 17607	                            let start = (viewport - terminal_width).min(viewport).max(0.0);
 17608	                            let local_x = x - start;
 17609	                            let ratio = clamp_split_ratio(this.terminal_sidebar.layout.split_ratio);
 17610	                            let primary_width = if this.terminal_sidebar.layout.secondary.is_some()
 17611	                            {
 17612	                                terminal_width * ratio
 17613	                            } else {
 17614	                                terminal_width
 17615	                            };
 17616	                            let target_pane = if this.terminal_sidebar.layout.secondary.is_some()
 17617	                                && local_x >= primary_width
 17618	                            {
 17619	                                "secondary"
 17620	                            } else {
 17621	                                "primary"
 17622	                            };
 17623	                            if y <= 38.0 {
 17624	                                let target_start = if target_pane == "secondary" {
 17625	                                    primary_width
 17626	                                } else {
 17627	                                    0.0
 17628	                                };
 17629	                                let width_estimate = 90.0;
 17630	                                let index = ((local_x - target_start - 10.0) / width_estimate)
 17631	                                    .floor()
 17632	                                    .max(0.0) as usize;
 17633	                                let _ = this.terminal_sidebar.place(&drag.key, target_pane, index);
 17634	                            } else if target_pane != drag.pane_id {
 17635	                                let index = if target_pane == "secondary" {
 17636	                                    this.terminal_sidebar
 17637	                                        .layout
 17638	                                        .secondary
 17639	                                        .as_ref()
 17640	                                        .map(|pane| pane.tabs.len())
 17641	                                        .unwrap_or(0)
 17642	                                } else {
 17643	                                    this.terminal_sidebar.layout.primary.tabs.len()
 17644	                                };
 17645	                                let _ = this.terminal_sidebar.place(&drag.key, target_pane, index);
 17646	                            } else if this.terminal_sidebar.layout.secondary.is_none()
 17647	                                && local_x > terminal_width * 0.6
 17648	                            {
 17649	                                let _ = this.terminal_sidebar.split(&drag.key);
 17650	                            }
 17651	                            cx.notify();
 17652	                        }
 17653	                    }
 17654	                }),
 17655	            )
 17656	            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
 17657	                if !event.dragging() {
 17658	                    this.sidebar_drag = None;
 17659	                    this.right_split_drag = None;
 17660	                    this.right_float_drag = None;
 17661	                    this.right_tab_drag = None;
 17662	                    return;
 17663	                }
 17664	                let x = f32::from(event.position.x);
 17665	                let y = f32::from(event.position.y);
 17666	                if let Some(drag) = this.right_tab_drag.as_mut() {
 17667	                    drag.x = x;
 17668	                    drag.y = y;
 17669	                    cx.notify();
 17670	                }
 17671	                if let Some((origin, width)) = this.sidebar_drag {
 17672	                    this.sidebar_width = layout::clamp_width(
 17673	                        width + x - origin,
 17674	                        layout::SIDEBAR_MIN,
 17675	                        layout::SIDEBAR_MAX,
 17676	                    );
 17677	                    cx.notify();
 17678	                }
 17679	                if let Some((origin, start_ratio)) = this.right_split_drag {
 17680	                    let width = this.terminal_sidebar.layout.width.max(1.0);
 17681	                    this.terminal_sidebar
 17682	                        .resize_split(start_ratio + (x - origin) / width);
 17683	                    cx.notify();
 17684	                }
 17685	                if let Some(drag) = this.right_float_drag.clone() {
 17686	                    let viewport_width = f32::from(window.viewport_size().width);
 17687	                    let viewport_height = f32::from(window.viewport_size().height);
 17688	                    if drag.resize {
 17689	                        let width = drag.width + x - drag.origin_x;
 17690	                        let height = drag.height + y - drag.origin_y;
 17691	                        this.terminal_sidebar
 17692	                            .resize_floating(&drag.pane_id, width, height);
 17693	                    } else {
 17694	                        let width = drag.width;
 17695	                        let height = drag.height;
 17696	                        let (next_x, next_y) = clamp_floating_position(
 17697	                            drag.x + x - drag.origin_x,
 17698	                            drag.y + y - drag.origin_y,
 17699	                            width,
 17700	                            height,
 17701	                            viewport_width,
 17702	                            viewport_height,
 17703	                        );
 17704	                        this.terminal_sidebar
 17705	                            .move_floating(&drag.pane_id, next_x, next_y);
 17706	                    }
 17707	                    cx.notify();
 17708	                }
 17709	            }));
 17710	        if columns.sidebar > 0.0 {
 17711	            root = root.child(self.sidebar(columns.sidebar, false, window, cx));
 17712	        }
 17713	        if let Some(panel_id) = self.sidebar_state.active_panel_id.clone()
 17714	            && let Some(panel) = self.main_panel(&panel_id, cx)
 17715	        {
 17716	            root = root.child(panel);
 17717	        } else {
 17718	            root = root.child(self.conversation(columns.center, window, cx));
 17719	        }
 17720	        if right_sidebar_width > 0.0 && !right_fullscreen {
 17721	            root = root.child(self.right_sidebar.clone());
 17722	        }
 17723	        if terminal_draw_width > 0.0 && !terminal_fullscreen {
 17724	            let height = f32::from(window.viewport_size().height);
 17725	            root = root.child(self.terminal_sidebar(terminal_draw_width, height, window, cx));
 17726	        }
 17727	        // Workspace files render as a tab inside the unified right dock surface.
 17728	        if !drawer && self.sidebar_open {
 17729	            let width = self.sidebar_width;
 17730	            root = root.child(
 17731	                div()
 17732	                    .id("left-panel-resize")
 17733	                    .absolute()
 17734	                    .top_0()
 17735	                    .bottom_0()
 17736	                    .left(px(columns.sidebar - 4.0))
 17737	                    .w(px(8.0))
 17738	                    .cursor(CursorStyle::ResizeLeftRight)
 17739	                    .focusable()
 17740	                    .tab_index(0)
 17741	                    .focus_ring_inset(cx)
 17742	                    .on_mouse_down(
 17743	                        MouseButton::Left,
 17744	                        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
 17745	                            this.sidebar_drag = Some((f32::from(event.position.x), width));
 17746	                            cx.stop_propagation();
 17747	                        }),
 17748	                    )
 17749	                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
 17750	                        let distance = match event.keystroke.key.as_str() {
 17751	                            "left" => -16.0,
 17752	                            "right" => 16.0,
 17753	                            _ => return,
 17754	                        };
 17755	                        this.sidebar_width = layout::clamp_width(
 17756	                            width + distance,
 17757	                            layout::SIDEBAR_MIN,
 17758	                            layout::SIDEBAR_MAX,
 17759	                        );
 17760	                        cx.stop_propagation();
 17761	                        cx.notify();
 17762	                    })),
 17763	            );
 17764	        }
 17765	        if right_fullscreen {
 17766	            root = root.child(
 17767	                div()
 17768	                    .absolute()
 17769	                    .top_0()
 17770	                    .right_0()
 17771	                    .bottom_0()
 17772	                    .w(px(viewport + 1.0))
 17773	                    .child(self.right_sidebar.clone()),
 17774	            );
 17775	        }
 17776	        if terminal_fullscreen {
 17777	            let height = f32::from(window.viewport_size().height);
 17778	            root = root.child(
 17779	                div()
 17780	                    .id("right-dock-fullscreen-layer")
 17781	                    .absolute()
 17782	                    .top_0()
 17783	                    .right_0()
 17784	                    .bottom_0()
 17785	                    .w(px(viewport + 1.0))
 17786	                    .child(self.terminal_sidebar(terminal_draw_width, height, window, cx)),
 17787	            );
 17788	        }
 17789	        root = root.child(self.open_toast.clone());
 17790	        root = root.child(self.workspace_toast.clone());
 17791	        root = root.child(self.session_rename_dialog.clone());
 17792	        root = root.child(self.workspace_dialogs.clone());
 17793	        root = root.child(self.archive_confirm_dialog.clone());
 17794	        if self.settings_state.open {
 17795	            let rows = self.settings_rows(cx);
 17796	            self.settings_panel_focus.sync_rows(&rows, cx);
 17797	            let active = self
 17798	                .settings_state
 17799	                .resolved_active(rows.as_slice())
 17800	                .map(str::to_owned);
 17801	            let initial_focus = self
 17802	                .settings_panel_focus
 17803	                .initial_focus(active.as_deref())
 17804	                .clone();
 17805	            let body = self.settings_section_body(active.as_deref(), window, cx);
 17806	            let settings_sections = self.settings_sections.clone();
 17807	            let focus_panel = self.settings_focus_pending;
 17808	            if focus_panel && self.settings_previous_focus.is_none() {
 17809	                self.settings_previous_focus = window.focused(cx);
 17810	            }
 17811	            self.settings_focus_pending = false;
 17812	            root = root.child(render_settings_panel(
 17813	                &self.settings_sections,
 17814	                &rows,
 17815	                active.as_deref(),
 17816	                Some(&self.settings_document),
 17817	                &self.settings_nav_scroll,
 17818	                &self.settings_options_scroll,
 17819	                body,
 17820	                f32::from(window.viewport_size().width),
 17821	                f32::from(window.viewport_size().height),
 17822	                window.is_fullscreen(),
 17823	                &self.settings_panel_focus,
 17824	                cx.global::<Catalog>().locale(),
 17825	                &self.settings_dispatch,
 17826	                cx,
 17827	            ));
 17828	            if focus_panel {
 17829	                initial_focus.focus(window);
 17830	            }
 17831	        }
 17832	        if let Some(mount) = &self.onboarding_mount {
 17833	            match mount {
 17834	                SettingsOnboardingMount::Welcome { entity, .. } => {
 17835	                    root = root.child(entity.clone());
 17836	                }
 17837	                SettingsOnboardingMount::DeepSeek { entity, .. } => {
 17838	                    root = root.child(entity.clone());
 17839	                }
 17840	            }
 17841	        }
 17842	        root = root.child(
 17843	            self.account_ui
 17844	                .update(cx, |ui, cx| ui.render_shell_overlay(window, cx)),
 17845	        );
 17846	        if drawer && self.sidebar_open {
 17847	            let width = layout::SIDEBAR_DEFAULT.min(viewport);
 17848	            root = root
 17849	                .child(
 17850	                    div()
 17851	                        .id("drawer-mask")
 17852	                        .absolute()
 17853	                        .inset_0()
 17854	                        .bg(p.alias_bg_mask_1)
 17855	                        .on_click(cx.listener(|this, _, _, cx| {
 17856	                            this.sidebar_open = false;
 17857	                            cx.notify();
 17858	                        })),
 17859	                )
 17860	                .child(
 17861	                    div()
 17862	                        .absolute()
 17863	                        .top_0()
 17864	                        .left_0()
 17865	                        .h_full()
 17866	                        .shadow(cx.theme().elevation_prominent(p.alias_border_l2))
 17867	                        .child(self.sidebar(width, true, window, cx)),
 17868	                );
 17869	        }
 17870	        let account_overlay = self
 17871	            .account_ui
 17872	            .update(cx, |ui, cx| ui.render_shell_overlay(window, cx));
 17873	        root.child(account_overlay)
 17874	    }
 17875	}
 17876	
 17877	#[cfg(test)]
 17878	mod settings_composition_tests {
 17879	    use super::*;
 17880	
 17881	    #[test]
 17882	    fn product_sections_project_the_oracle_roster_order() {
 17883	        let registry = SettingsSectionRegistry::new();
 17884	        let _registrations = register_product_settings_sections(&registry);
 17885	        let rows = registry.rows(Locale::En);
 17886	        assert_eq!(
 17887	            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
 17888	            ["general", "models", "plugins", "agent-presets"]
 17889	        );
 17890	        assert_eq!(
 17891	            rows.iter().map(|row| row.order).collect::<Vec<_>>(),
 17892	            [0, 10, 15, 20]
 17893	        );
 17894	    }
 17895	
 17896	    #[test]
 17897	    fn account_registration_is_conditional_and_dropped_on_sign_out() {
 17898	        let registry = SettingsSectionRegistry::new();
 17899	        let _registrations = register_product_settings_sections(&registry);
 17900	        assert!(
 17901	            !registry
 17902	                .rows(Locale::En)
 17903	                .iter()
 17904	                .any(|row| row.id == "account")
 17905	        );
 17906	        let account = register_account_settings_section(&registry);
 17907	        let rows = registry.rows(Locale::En);
 17908	        assert_eq!(rows.first().map(|row| row.id.as_str()), Some("account"));
 17909	        assert_eq!(rows.first().map(|row| row.order), Some(-10));
 17910	        drop(account);
 17911	        assert!(
 17912	            !registry
 17913	                .rows(Locale::En)
 17914	                .iter()
 17915	                .any(|row| row.id == "account")
 17916	        );
 17917	    }
 17918	}
 17919	
 17920	struct ShortcutTooltip {
 17921	    label: SharedString,
 17922	    keys: Vec<String>,
 17923	}
 17924	
 17925	impl Render for ShortcutTooltip {
 17926	    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
 17927	        let p = cx.theme().palette;
 17928	        let mut root = div()
 17929	            .px(px(8.0))
 17930	            .py(px(4.0))
 17931	            .rounded(px(radius::SM))
 17932	            .bg(p.alias_tooltip_bg)
 17933	            .text_color(p.alias_tooltip_label)
 17934	            .text_size(px(12.0))
 17935	            .line_height(px(18.0))
 17936	            .flex()
 17937	            .items_center()
 17938	            .gap(px(5.0))
 17939	            .child(self.label.clone());
 17940	        for key in &self.keys {
 17941	            root = root.child(
 17942	                div()
 17943	                    .min_w(px(18.0))
 17944	                    .h(px(18.0))
 17945	                    .px(px(4.0))
 17946	                    .rounded(px(4.0))
 17947	                    .border(px(0.5))
 17948	                    .border_color(p.alias_border_l2)
 17949	                    .flex()
 17950	                    .items_center()
 17951	                    .justify_center()
 17952	                    .text_size(px(11.0))
 17953	                    .line_height(px(14.0))
 17954	                    .child(key.clone()),
 17955	            );
 17956	        }
 17957	        root
 17958	    }
 17959	}
 17960	
 17961	struct Tooltip(SharedString);
 17962	
 17963	impl Render for Tooltip {
 17964	    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
 17965	        let p = cx.theme().palette;
 17966	        div()
 17967	            .px(px(8.0))
 17968	            .py(px(4.0))
 17969	            .rounded(px(radius::SM))
 17970	            .bg(p.alias_tooltip_bg)
 17971	            .text_color(p.alias_tooltip_label)
 17972	            .text_size(px(12.0))
 17973	            .line_height(px(18.0))
 17974	            .child(self.0.clone())
 17975	    }
 17976	}
 17977	
 17978	#[cfg(target_os = "macos")]
 17979	fn apply_sidebar_vibrancy_material() {
 17980	    use cocoa::appkit::{NSVisualEffectMaterial, NSVisualEffectView, NSWindow};
 17981	    use cocoa::base::id;
 17982	    use objc::{class, msg_send, sel, sel_impl};
 17983	
 17984	    unsafe {
 17985	        let app: id = msg_send![class!(NSApplication), sharedApplication];
 17986	        let windows: id = msg_send![app, windows];
 17987	        let window_count: usize = msg_send![windows, count];
 17988	        for window_index in 0..window_count {
 17989	            let window: id = msg_send![windows, objectAtIndex: window_index];
 17990	            let content: id = window.contentView();
 17991	            if content.is_null() {
 17992	                continue;
 17993	            }
 17994	            let subviews: id = msg_send![content, subviews];
 17995	            let view_count: usize = msg_send![subviews, count];
 17996	            for view_index in 0..view_count {
 17997	                let view: id = msg_send![subviews, objectAtIndex: view_index];
 17998	                let is_effect_view: bool =
 17999	                    msg_send![view, isKindOfClass: class!(NSVisualEffectView)];
 18000	                if is_effect_view {
 18001	                    // gpui's generic blurred window uses Selection; Electron's
 18002	                    // `vibrancy: "sidebar"` contract requires Sidebar.
 18003	                    view.setMaterial_(NSVisualEffectMaterial::Sidebar);
 18004	                }
 18005	            }
 18006	        }
 18007	    }
 18008	}
 18009	
 18010	#[cfg(not(target_os = "macos"))]
 18011	fn apply_sidebar_vibrancy_material() {}
 18012	
 18013	fn open_main_window(runtime: Entity<ChatRuntime>, host_bridge: HostBridge, cx: &mut App) {
 18014	    let platform = Platform::current();
 18015	    let title = cx.t(ns::COMMON, "brand.localBuild");
 18016	    let options = main_window_options(cx, platform, title);
 18017	    cx.open_window(options, |window, cx| {
 18018	        cx.new(|cx| HarnessShell::new(window, cx, runtime.clone(), host_bridge.clone()))
 18019	    })
 18020	    .expect("open main window");
 18021	    apply_sidebar_vibrancy_material();
 18022	}
 18023	
 18024	/// Re-execute this binary after the current process exits. A direct child
 18025	/// spawned before quit would forward to the still-running single-instance
 18026	/// owner and exit, losing the restart, so on Unix a detached shell waits for
 18027	/// this process id to disappear before exec-ing the binary again; elsewhere
 18028	/// the child is spawned directly as a best-effort fallback. All streams are
 18029	/// detached and the trampoline holds no state beyond the exit wait.
 18030	fn spawn_relaunch_trampoline() {
 18031	    let Ok(exe) = std::env::current_exe() else {
 18032	        return;
 18033	    };
 18034	    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
 18035	    #[cfg(unix)]
 18036	    let spawned = {
 18037	        let script = format!(
 18038	            "while kill -0 {} 2>/dev/null; do sleep 0.2; done; exec \"$0\" \"$@\"",
 18039	            std::process::id()
 18040	        );
 18041	        std::process::Command::new("/bin/sh")
 18042	            .arg("-c")
 18043	            .arg(script)
 18044	            .arg(exe.as_os_str())
 18045	            .args(&args)
 18046	            .stdin(std::process::Stdio::null())
 18047	            .stdout(std::process::Stdio::null())
 18048	            .stderr(std::process::Stdio::null())
 18049	            .spawn()
 18050	    };
 18051	    #[cfg(not(unix))]
 18052	    let spawned = std::process::Command::new(exe.as_os_str())
 18053	        .args(&args)
 18054	        .stdin(std::process::Stdio::null())
 18055	        .stdout(std::process::Stdio::null())
 18056	        .stderr(std::process::Stdio::null())
 18057	        .spawn();
 18058	    if let Err(error) = spawned {
 18059	        eprintln!("dsh-gpui: relaunch trampoline spawn failed: {error}");
 18060	    }
 18061	}
 18062	
 18063	/// Focus or recreate the primary window, never during quit.
 18064	fn focus_primary_window(
 18065	    launch: &launch::Launch,
 18066	    runtime: Entity<ChatRuntime>,
 18067	    host_bridge: HostBridge,
 18068	    cx: &mut App,
 18069	) {
 18070	    if launch.is_quitting() {
 18071	        return;
 18072	    }
 18073	    match cx.windows().first().copied() {
 18074	        Some(window) => {
 18075	            let _ = window.update(cx, |_, window, _| window.activate_window());
 18076	        }
 18077	        None => open_main_window(runtime, host_bridge, cx),
 18078	    }
 18079	    cx.activate(true);
 18080	}
 18081	
 18082	fn shell_key_bindings(command_keys: bool) -> Vec<KeyBinding> {
 18083	    let mut bindings = Vec::new();
 18084	    if command_keys {
 18085	        bindings.extend([
 18086	            KeyBinding::new("secondary-b", ToggleSidebar, None),
 18087	            KeyBinding::new("secondary-n", NewSession, None),
 18088	        ]);
 18089	    }
 18090	    bindings.extend([
 18091	        KeyBinding::new("tab", FocusNext, None),
 18092	        KeyBinding::new("shift-tab", FocusPrevious, None),
 18093	    ]);
 18094	    if command_keys {
 18095	        bindings.extend([
 18096	            KeyBinding::new("secondary-j", ToggleTerminal, None),
 18097	            KeyBinding::new("secondary-t", NewTerminal, None),
 18098	            KeyBinding::new("secondary-shift-f", ToggleFiles, None),
 18099	        ]);
 18100	    }
 18101	    bindings.push(KeyBinding::new("cmd-q", Quit, None));
 18102	    bindings
 18103	}
 18104	
 18105	fn main() {
 18106	    let mut launch = match launch::Launch::claim() {
 18107	        launch::Startup::Owner(launch) => launch,
 18108	        launch::Startup::Forwarded => return,
 18109	    };
 18110	    let activations = launch.activations();
 18111	    let backend_states = launch.backend_states();
 18112	    let launch = std::rc::Rc::new(launch);
 18113	    let host_bridge = HostBridge {
 18114	        backend: launch.backend(),
 18115	        backend_error: launch.backend_error(),
 18116	        runtime: launch.runtime_handle(),
 18117	    };
 18118	    // Client services (session controller, composer, streams) spawn tokio
 18119	    // tasks from synchronous gpui main-thread calls. Entering the launch
 18120	    // runtime gives those spawns a reactor; the tasks still run on the
 18121	    // runtime's worker threads, never on the main thread itself.
 18122	    let _runtime_context = host_bridge.runtime.enter();
 18123	    let runtime_slot: Rc<RefCell<Option<Entity<ChatRuntime>>>> = Rc::new(RefCell::new(None));
 18124	    let application = Application::new().with_assets(DshAssets::new());
 18125	    {
 18126	        let launch = launch.clone();
 18127	        application.on_open_urls(move |urls| launch.open_urls(urls));
 18128	    }
 18129	    {
 18130	        let launch = launch.clone();
 18131	        let runtime_slot = runtime_slot.clone();
 18132	        let host_bridge = host_bridge.clone();
 18133	        application.on_reopen(move |cx| {
 18134	            if cx.windows().is_empty()
 18135	                && let Some(runtime) = runtime_slot.borrow().clone()
 18136	            {
 18137	                focus_primary_window(&launch, runtime, host_bridge.clone(), cx);
 18138	            }
 18139	        });
 18140	    }
 18141	    application.run(move |cx: &mut App| {
 18142	        let runtime = cx.new(|_| ChatRuntime::default());
 18143	        *runtime_slot.borrow_mut() = Some(runtime.clone());
 18144	        let system = appearance_from_window(cx.window_appearance());
 18145	        dsh_ui_prelude::init(cx, system, Locale::detect());
 18146	        cx.bind_keys([
 18147	            KeyBinding::new("secondary-b", ToggleSidebar, None),
 18148	            KeyBinding::new("secondary-n", NewSession, None),
 18149	            KeyBinding::new("tab", FocusNext, None),
 18150	            KeyBinding::new("shift-tab", FocusPrevious, None),
 18151	            KeyBinding::new("escape", CloseDrawer, None),
 18152	            KeyBinding::new("secondary-j", ToggleTerminal, None),
 18153	            KeyBinding::new("ctrl-`", NewTerminal, None),
 18154	            KeyBinding::new("secondary-shift-f", ToggleFiles, None),
 18155	            KeyBinding::new("cmd-q", Quit, None),
 18156	        ]);
 18157	        cx.bind_keys(shell_key_bindings(true));
 18158	        {
 18159	            let launch = launch.clone();
 18160	            cx.on_action(move |_: &Quit, cx| {
 18161	                let stopped = launch.quit();
 18162	                cx.spawn(async move |cx| {
 18163	                    stopped.await;
 18164	                    let _ = cx.update(|cx| cx.quit());
 18165	                })
 18166	                .detach();
 18167	            });
 18168	        }
 18169	        if let Some(mut activations) = activations {
 18170	            let launch = launch.clone();
 18171	            let runtime = runtime.clone();
 18172	            let host_bridge = host_bridge.clone();
 18173	            cx.spawn(async move |cx| {
 18174	                while activations.recv().await.is_some() {
 18175	                    let launch = launch.clone();
 18176	                    let runtime = runtime.clone();
 18177	                    let host_bridge = host_bridge.clone();
 18178	                    if cx
 18179	                        .update(|cx| focus_primary_window(&launch, runtime, host_bridge, cx))
 18180	                        .is_err()
 18181	                    {
 18182	                        break;
 18183	                    }
 18184	                }
 18185	            })
 18186	            .detach();
 18187	        }
 18188	        if let Some(mut states) = backend_states {
 18189	            let backend = launch.backend();
 18190	            let handle = launch.runtime_handle();
 18191	            let runtime = runtime.clone();
 18192	            let (created_tx, mut created_rx) = tokio::sync::mpsc::unbounded_channel();
 18193	            // Capacity-one coalescing channel: the select arm only triggers
 18194	            // one `cx.notify()` per receipt, so a queued notification makes
 18195	            // further sends redundant and the queue stays count-bounded.
 18196	            let (workspace_changed_tx, mut workspace_changed_rx) =
 18197	                tokio::sync::mpsc::channel::<()>(1);
 18198	            cx.spawn(async move |cx| {
 18199	                let mut connecting = false;
 18200	                loop {
 18201	                    tokio::select! {
 18202	                        state = states.recv() => {
 18203	                            let Some(state) = state else { break };
 18204	                            let ui_state = state.clone();
 18205	                            let _ = runtime.update(cx, |runtime, cx| {
 18206	                                runtime.backend_revision = runtime.backend_revision.saturating_add(1);
 18207	                                if let launch::BackendState::Error { message } = &ui_state {
 18208	                                    runtime.error = Some(message.clone());
 18209	                                }
 18210	                                runtime.backend_state = Some(ui_state);
 18211	                                cx.notify();
 18212	                            });
 18213	                            eprintln!("dsh-gpui: backend {state:?}");
 18214	                            if state == launch::BackendState::Ready && !connecting {
 18215	                                connecting = true;
 18216	                                let Some(backend) = backend.clone() else { continue };
 18217	                                let tx = created_tx.clone();
 18218	                                let workspace_changed_tx = workspace_changed_tx.clone();
 18219	                                handle.spawn(async move {
 18220	                                    let result = async {
 18221	                                        let (_, host) = backend.host().ok_or("backend host unavailable")?;
 18222	                                        let process = host.process().ok_or("backend process unavailable")?;
 18223	                                        let ready = process.ready().await.map_err(|e| e.to_string())?;
 18224	                                        let client = remote::HostUnaryClient::new(
 18225	                                            ready.url,
 18226	                                            ready.authentication_cookie,
 18227	                                        );
 18228	                                        let workspace_remote =
 18229	                                            remote::NativeWorkspaceRemote::new(client.clone());
 18230	                                        let workspaces = Arc::new(
 18231	                                            workspace_api::ClientWorkspaceModel::new(Arc::new(workspace_remote)),
 18232	                                        );
 18233	                                        let workspace_notify = workspace_changed_tx.clone();
 18234	                                        let workspace_subscription = workspaces.subscribe_owned(Arc::new(move || {
 18235	                                            let _ = workspace_notify.try_send(());
 18236	                                        }));
 18237	                                        let follow = remote::NativeWorkspaceFollowControl::start(
 18238	                                            client.clone(),
 18239	                                            workspaces.clone(),
 18240	                                        );
 18241	                                        let terminal_remote = Arc::new(remote::NativeTerminalRemote::new(client.clone()));
 18242	                                        let terminal_storage = terminal::FileKeyValueStorage::new(
 18243	                                            launch::instance_directory().join("terminal-client.json"),
 18244	                                        );
 18245	                                        let terminals = ClientTerminals::start(terminal_remote, terminal_storage);
 18246	                                        let remotes = remote::native_session_remotes(client.base_url(), client.cookie());
 18247	                                        let sessions = ClientSessions::new(remotes);
 18248	                                        let session_control = remote::NativeSessionControl::start(
 18249	                                            client.clone(),
 18250	                                            sessions.clone(),
 18251	                                        );
 18252	                                        for _ in 0..16 {
 18253	                                            let workspace_ready = matches!(
 18254	                                                workspaces.snapshot().phase,
 18255	                                                WorkspaceListPhase::Ready
 18256	                                            );
 18257	                                            let sessions_ready = matches!(
 18258	                                                sessions.list_snapshot().phase,
 18259	                                                api::SessionListPhase::Ready
 18260	                                            );
 18261	                                            if workspace_ready && sessions_ready {
 18262	                                                break;
 18263	                                            }
 18264	                                            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
 18265	                                        }
 18266	                                        let mut snapshot = workspaces.snapshot();
 18267	                                        let session_list = sessions.list_snapshot();
 18268	                                        if snapshot.items.is_empty() && session_list.ids.is_empty() {
 18269	                                            let initialized = workspaces.initialize_default(None).await;
 18270	                                            if let workspace_api::RemoteResult::Err(error) = initialized {
 18271	                                                Err(format!("{}: {}", error.code, error.message))?
 18272	                                            }
 18273	                                            snapshot = workspaces.snapshot();
 18274	                                        }
 18275	                                        let target = recent_workspace_id(&snapshot.items, &session_list);
 18276	                                        let (id, hint) = if let Some(target) = target {
 18277	                                            let hint = connect_workspace_session(
 18278	                                                sessions.clone(),
 18279	                                                workspaces.clone(),
 18280	                                                target,
 18281	                                                None,
 18282	                                            )
 18283	                                            .await?;
 18284	                                            (hint.session_id.clone(), Some(hint))
 18285	                                        } else {
 18286	                                            let cwd = std::env::current_dir()
 18287	                                                .ok()
 18288	                                                .map(|path| path.display().to_string());
 18289	                                            let id = sessions
 18290	                                                .create(api::SessionCreateRequest {
 18291	                                                    workspace_id: None,
 18292	                                                    cwd,
 18293	                                                    session_id: None,
 18294	                                                    agent_preset: None,
 18295	                                                })
 18296	                                                .await
 18297	                                                .map_err(|error| error.to_string())?;
 18298	                                            (id, None)
 18299	                                        };
 18300	                                        Ok::<_, String>((
 18301	                                            sessions,
 18302	                                            workspaces,
 18303	                                            follow,
 18304	                                            session_control,
 18305	                                            workspace_subscription,
 18306	                                            id,
 18307	                                            terminals,
 18308	                                            client,
 18309	                                            hint,
 18310	                                            tokio::runtime::Handle::current(),
 18311	                                        ))
 18312	                                    }
 18313	                                    .await;
 18314	                                    let _ = tx.send(result);
 18315	                                });
 18316	                            }
 18317	                        }
 18318	                        workspace_changed = workspace_changed_rx.recv() => {
 18319	                            if workspace_changed.is_some() {
 18320	                                let _ = runtime.update(cx, |_, cx| cx.notify());
 18321	                            }
 18322	                        }
 18323	                        created = created_rx.recv() => {
 18324	                            let Some(result) = created else { break };
 18325	                            match result {
 18326	                                Ok((
 18327	                                    sessions,
 18328	                                    workspaces,
 18329	                                    follow,
 18330	                                    session_control,
 18331	                                    workspace_subscription,
 18332	                                    id,
 18333	                                    terminals,
 18334	                                    client,
 18335	                                    hint,
 18336	                                    host_runtime,
 18337	                                )) => {
 18338	                                    let mut workspace_invalidations = workspaces.invalidations();
 18339	                                    let (session_list_tx, mut session_list_invalidations) =
 18340	                                        tokio::sync::watch::channel(0_u64);
 18341	                                    let session_list_subscription = sessions.subscribe_list(Arc::new(move || {
 18342	                                        session_list_tx.send_modify(|revision| {
 18343	                                            *revision = revision.wrapping_add(1);
 18344	                                        });
 18345	                                    }));
 18346	                                    let sessions_for_runtime = sessions.clone();
 18347	                                    let terminals_for_runtime = terminals.clone();
 18348	                                    let _ = runtime.update(cx, |runtime, cx| {
 18349	                                        runtime.workspaces = Some(workspaces);
 18350	                                        runtime.workspace_follow = Some(follow);
 18351	                                        runtime.session_control = Some(session_control);
 18352	                                        runtime.workspace_subscription = Some(workspace_subscription);
 18353	                                        runtime.session_client = Some(client);
 18354	                                        runtime.host_runtime = Some(host_runtime);
 18355	                                        runtime.sessions = Some(sessions_for_runtime);
 18356	                                        runtime.terminals = Some(terminals_for_runtime);
 18357	                                        runtime.session_list_subscription = Some(session_list_subscription);
 18358	                                        runtime.error = None;
 18359	                                        cx.notify();
 18360	                                    });
 18361	                                    let runtime_for_invalidations = runtime.clone();
 18362	                                    cx.spawn(async move |cx| {
 18363	                                        loop {
 18364	                                            let workspace_changed = workspace_invalidations.changed();
 18365	                                            let sessions_changed = session_list_invalidations.changed();
 18366	                                            tokio::pin!(workspace_changed, sessions_changed);
 18367	                                            let alive = tokio::select! {
 18368	                                                changed = &mut workspace_changed => changed.is_ok(),
 18369	                                                changed = &mut sessions_changed => changed.is_ok(),
 18370	                                            };
 18371	                                            if !alive {
 18372	                                                break;
 18373	                                            }
 18374	                                            if runtime_for_invalidations
 18375	                                                .update(cx, |_, cx| cx.notify())
 18376	                                                .is_err()
 18377	                                            {
 18378	                                                break;
 18379	                                            }
 18380	                                        }
 18381	                                    })
 18382	                                    .detach();
 18383	                                    let _ = cx.update(|cx| {
 18384	                                        install_session_runtime(
 18385	                                            runtime.clone(),
 18386	                                            sessions,
 18387	                                            terminals,
 18388	                                            id,
 18389	                                            hint,
 18390	                                            cx,
 18391	                                        )
 18392	                                    });
 18393	                                }
 18394	                                Err(error) => {
 18395	                                    let _ = runtime.update(cx, |runtime, cx| {
 18396	                                        runtime.error = Some(error);
 18397	                                        cx.notify();
 18398	                                    });
 18399	                                }
 18400	                            }
 18401	                        }
 18402	                    }
 18403	                }
 18404	            })
 18405	            .detach();
 18406	        }
 18407	        launch.start_backend();
 18408	        open_main_window(runtime.clone(), host_bridge.clone(), cx);
 18409	        cx.activate(true);
 18410	    });
 18411	}
 18412	
 18413	#[cfg(test)]
 18414	mod permission_settings_tests {
 18415	    use super::*;
 18416	
 18417	    fn preset(value: &str) -> Value {
 18418	        json!({
 18419	            "value": value,
 18420	            "name": value,
 18421	            "description": format!("{value} preset"),
 18422	        })
 18423	    }
 18424	
 18425	    #[test]
 18426	    fn permission_catalog_parse_preserves_host_options_and_default() {
 18427	        let catalog = parse_permission_catalog(json!({
 18428	            "options": [preset("read-only"), preset("workspace-write"), preset("danger-full-access"), preset("auto")],
 18429	            "defaultOptions": [preset("read-only"), preset("workspace-write"), preset("danger-full-access")],
 18430	            "defaultPreset": "workspace-write",
 18431	        }))
 18432	        .expect("valid permission catalog");
 18433	        assert_eq!(catalog.session_options.len(), 4);
 18434	        assert_eq!(catalog.default_options.len(), 3);
 18435	        assert_eq!(catalog.default_preset, "workspace-write");
 18436	        assert_eq!(
 18437	            catalog.default_options[2].label(|key| match key {
 18438	                "preset.fullAccess" => Some("Full access".into()),
 18439	                _ => None,
 18440	            }),
 18441	            "Full access"
 18442	        );
 18443	    }
 18444	
 18445	    #[test]
 18446	    fn permission_catalog_parse_enforces_count_and_text_budgets() {
 18447	        let mut options = Vec::new();
 18448	        for index in 0..65 {
 18449	            options.push(preset(&format!("preset-{index}")));
 18450	        }
 18451	        let error = parse_permission_catalog(json!({
 18452	            "options": options,
 18453	            "defaultOptions": [preset("read-only")],
 18454	            "defaultPreset": "read-only",
 18455	        }))
 18456	        .expect_err("option count is bounded");
 18457	        assert!(error.contains("memory budget"));
 18458	
 18459	        let mut long = preset("read-only");
 18460	        long["name"] = json!("x".repeat(4097));
 18461	        let error = parse_permission_catalog(json!({
 18462	            "options": [long.clone()],
 18463	            "defaultOptions": [long],
 18464	            "defaultPreset": "read-only",
 18465	        }))
 18466	        .expect_err("long preset text is bounded");
 18467	        assert!(error.contains("memory budget"));
 18468	    }
 18469	
 18470	    #[test]
 18471	    fn permission_mutation_write_carries_namespace_path_value_and_revision() {
 18472	        let args = permission_mutation_args(&PermissionMutation {
 18473	            preset: "danger-full-access".into(),
 18474	            settings_revision: Some(17),
 18475	        });
 18476	        assert_eq!(
 18477	            args,
 18478	            json!({
 18479	                "ns": "permission",
 18480	                "ops": [{ "op": "set", "path": ["defaultPreset"], "value": "danger-full-access" }],
 18481	                "expectedRevision": 17,
 18482	            })
 18483	        );
 18484	    }
 18485	
 18486	    #[test]
 18487	    fn welcome_acknowledgement_write_uses_exact_settings_wire_object() {
 18488	        let args = settings_mutate_args(
 18489	            WELCOME_NOTICE_SETTINGS_NAMESPACE,
 18490	            json!([{ "op": "set", "path": [WELCOME_NOTICE_ACK_FIELD], "value": WELCOME_NOTICE_VERSION }]),
 18491	            Some(23),
 18492	        );
 18493	        assert_eq!(
 18494	            args,
 18495	            json!({
 18496	                "ns": "ui-settings-general",
 18497	                "ops": [{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1" }],
 18498	                "expectedRevision": 23,
 18499	            })
 18500	        );
 18501	    }
 18502	
 18503	    #[test]
 18504	    fn settings_mutate_write_uses_named_wire_object_and_omits_unfenced_revision() {
 18505	        assert_eq!(
 18506	            settings_mutate_args(
 18507	                "ui-settings-general",
 18508	                json!([{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1" }]),
 18509	                None,
 18510	            ),
 18511	            json!({
 18512	                "ns": "ui-settings-general",
 18513	                "ops": [{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1" }],
 18514	            })
 18515	        );
 18516	    }
 18517	
 18518	    #[test]
 18519	    fn positional_settings_mutate_projects_exact_typert_wire_names() {
 18520	        let args = positional_rpc_args(
 18521	            "settings/mutate",
 18522	            vec![
 18523	                json!("ui-settings-general"),
 18524	                json!([{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1" }]),
 18525	                json!(7),
 18526	            ],
 18527	        )
 18528	        .expect("settings mutate projection");
 18529	        assert_eq!(
 18530	            args,
 18531	            json!({
 18532	                "ns": "ui-settings-general",
 18533	                "ops": [{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026-09-28.1" }],
 18534	                "expectedRevision": 7,
 18535	            })
 18536	        );
 18537	    }
 18538	
 18539	    #[test]
 18540	    fn positional_describe_projects_empty_object_not_array() {
 18541	        assert_eq!(
 18542	            positional_rpc_args("settings/describe", Vec::new()).expect("describe projection"),
 18543	            json!({})
 18544	        );
 18545	    }
 18546	
 18547	    #[test]
 18548	    fn unmapped_positional_rpc_fails_before_transport() {
 18549	        let error = positional_rpc_args("unknown/positional", vec![json!(1)])
 18550	            .expect_err("unmapped positional calls are rejected");
 18551	        assert!(error.message.contains("no wire-name projection"));
 18552	    }
 18553	}
 18554	
 18555	#[cfg(test)]
 18556	mod tests {
 18557	    use super::*;
 18558	
 18559	    #[test]
 18560	    fn onboarding_completion_applies_oracle_preference_rules() {
 18561	        // Oracle `finish`: office completions collapse to compact without
 18562	        // developer tools, development completions keep the chosen process and
 18563	        // enable detailed usage plus developer tools, skips stay standard.
 18564	        assert_eq!(
 18565	            derive_onboarding_completion("completed", Some("office"), Some("detailed")),
 18566	            ("compact".to_owned(), "compact".to_owned(), false)
 18567	        );
 18568	        assert_eq!(
 18569	            derive_onboarding_completion("completed", Some("development"), Some("detailed")),
 18570	            ("detailed".to_owned(), "detailed".to_owned(), true)
 18571	        );
 18572	        assert_eq!(
 18573	            derive_onboarding_completion("skipped", Some("office"), Some("detailed")),
 18574	            ("standard".to_owned(), "compact".to_owned(), false)
 18575	        );
 18576	    }
 18577	
 18578	    #[test]
 18579	    fn composer_submission_body_preserves_exact_nonempty_draft_text() {
 18580	        assert_eq!(composer_submission_body("  \n\t"), None);
 18581	        assert_eq!(
 18582	            composer_submission_body("  hello  \n"),
 18583	            Some("  hello  \n".to_owned())
 18584	        );
 18585	    }
 18586	
 18587	    #[gpui::test]
 18588	    async fn shell_hero_composer_layout_uses_conversation_width(cx: &mut gpui::TestAppContext) {
 18589	        let tokio_runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
 18590	        cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Light, Locale::En));
 18591	        let runtime = cx.update(|cx| cx.new(|_| ChatRuntime::default()));
 18592	        let host_bridge = HostBridge {
 18593	            backend: None,
 18594	            backend_error: None,
 18595	            runtime: tokio_runtime.handle().clone(),
 18596	        };
 18597	        let (view, cx) = cx.add_window_view(|window, cx| {
 18598	            HarnessShell::new(window, cx, runtime.clone(), host_bridge.clone())
 18599	        });
 18600	        view.update(cx, |this, cx| {
 18601	            // The right dock intentionally only opens against a live session,
 18602	            // so the harness binds one before applying right-panel pressure.
 18603	            this.runtime.update(cx, |runtime, _| {
 18604	                runtime.active_session_id = Some(api::SessionId::new("test-session"));
 18605	            });
 18606	            this.composer.update(cx, |bar, cx| {
 18607	                bar.editor().update(cx, |input, cx| {
 18608	                    input.set_draft(
 18609	                        Draft::new("abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz"),
 18610	                        cx,
 18611	                    );
 18612	                });
 18613	            });
 18614	            this.right_sidebar.update(cx, |view, _| {
 18615	                if !view.controller.is_expanded() {
 18616	                    view.controller.toggle_expanded();
 18617	                }
 18618	            });
 18619	        });
 18620	        cx.run_until_parked();
 18621	        let mut mismatches = Vec::new();
 18622	        for width in [1280.0, 1024.0, 800.0, 640.0, 500.0, 400.0] {
 18623	            cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(800.0)));
 18624	            cx.run_until_parked();
 18625	            let card = cx
 18626	                .debug_bounds("composer-card")
 18627	                .expect("composer card bounds");
 18628	            let input = cx
 18629	                .debug_bounds("composer-input-surface")
 18630	                .expect("composer input bounds");
 18631	            let card_width = f32::from(card.size.width);
 18632	            let input_width = f32::from(input.size.width);
 18633	            let input_height = f32::from(input.size.height);
 18634	            let column_width = cx
 18635	                .debug_bounds("conversation-column")
 18636	                .map(|bounds| f32::from(bounds.size.width))
 18637	                .expect("conversation column bounds");
 18638	            let expected_card = (column_width - 2.0 * (conv::HERO_PADDING_X + cm::SIDE_CLEARANCE))
 18639	                .min(cm::card_max_width(column_width));
 18640	            if (card_width - expected_card).abs() > 1.0 {
 18641	                mismatches.push(format!(
 18642	                    "viewport {width}: card {card_width} expected {expected_card} column {column_width}"
 18643	                ));
 18644	            }
 18645	            assert!(
 18646	                input_width >= card_width - cm::SCROLL_MARGIN_RIGHT - 1.0
 18647	                    && input_width <= card_width,
 18648	                "viewport {width}: input width {input_width} should fill card width {card_width}"
 18649	            );
 18650	            assert!(
 18651	                input_height < 180.0,
 18652	                "viewport {width}: horizontal wrapping should avoid a single-character column, got height {input_height} at width {input_width}"
 18653	            );
 18654	        }
 18655	        assert!(
 18656	            mismatches.is_empty(),
 18657	            "composer card width should track the conversation column: {}",
 18658	            mismatches.join("; ")
 18659	        );
 18660	    }
 18661	
 18662	    fn addressed_subagent(mode: api::SubagentMode) -> api::SubagentAddress {
 18663	        api::SubagentAddress {
 18664	            parent_session_id: api::SessionId::new("parent"),
 18665	            child_session_id: api::SessionId::new("child"),
 18666	            mode,
 18667	        }
 18668	    }
 18669	
 18670	    #[test]
 18671	    fn busy_enter_setting_defaults_to_queue() {
 18672	        assert_eq!(busy_enter_preference(None), InputSubmitMode::Queue);
 18673	        assert_eq!(
 18674	            busy_enter_preference(Some(&json!("steer"))),
 18675	            InputSubmitMode::Steer
 18676	        );
 18677	        assert_eq!(
 18678	            busy_enter_preference(Some(&json!("queue"))),
 18679	            InputSubmitMode::Queue
 18680	        );
 18681	    }
 18682	
 18683	    #[test]
 18684	    fn submission_matrix_matches_busy_gesture_semantics() {
 18685	        use ComposerSubmitGesture::{Accelerated, Enter};
 18686	        use InputSubmitMode::{Queue, Steer};
 18687	        for preferred in [Queue, Steer] {
 18688	            for gesture in [Enter, Accelerated] {
 18689	                assert_eq!(
 18690	                    resolve_submit_mode(preferred, false, gesture, true),
 18691	                    Queue,
 18692	                    "idle submissions always use followup/queue admission"
 18693	                );
 18694	            }
 18695	        }
 18696	        assert_eq!(resolve_submit_mode(Queue, true, Enter, true), Queue);
 18697	        assert_eq!(resolve_submit_mode(Queue, true, Accelerated, true), Steer);
 18698	        assert_eq!(resolve_submit_mode(Steer, true, Enter, true), Steer);
 18699	        assert_eq!(resolve_submit_mode(Steer, true, Accelerated, true), Queue);
 18700	    }
 18701	
 18702	    #[test]
 18703	    fn steering_capability_matches_subagent_mode() {
 18704	        let continuable = addressed_subagent(api::SubagentMode::Continuable);
 18705	        assert!(composer_steering_available(Some(&continuable)));
 18706	        assert!(composer_steering_available(None));
 18707	        for mode in [
 18708	            api::SubagentMode::OneShot,
 18709	            api::SubagentMode::Unknown,
 18710	            api::SubagentMode::External,
 18711	        ] {
 18712	            assert!(
 18713	                !composer_steering_available(Some(&addressed_subagent(mode))),
 18714	                "{mode:?} must degrade to followup/queue admission"
 18715	            );
 18716	        }
 18717	    }
 18718	
 18719	    #[test]
 18720	    fn input_mode_maps_to_the_host_wire_mode_without_relabeling() {
 18721	        assert_eq!(
 18722	            composer_prompt_mode(InputSubmitMode::Queue),
 18723	            PromptMode::Queue
 18724	        );
 18725	        assert_eq!(
 18726	            composer_prompt_mode(InputSubmitMode::Steer),
 18727	            PromptMode::Steer
 18728	        );
 18729	    }
 18730	
 18731	    fn session_summary(id: &str, cwd: Option<&str>) -> api::ClientSessionSummary {
 18732	        api::ClientSessionSummary {
 18733	            id: api::SessionId::new(id),
 18734	            title: None,
 18735	            display_title: id.to_owned(),
 18736	            cwd: cwd.map(str::to_owned),
 18737	            parent_id: None,
 18738	            origin: None,
 18739	            format_status: None,
 18740	            running: false,
 18741	            retained_by: HashMap::new(),
 18742	            blank: false,
 18743	            updated_at: 0,
 18744	            projection_values: None,
 18745	        }
 18746	    }
 18747	
 18748	    fn session_list(summaries: Vec<api::ClientSessionSummary>) -> api::SessionListState {
 18749	        let ids = summaries.iter().map(|summary| summary.id.clone()).collect();
 18750	        let by_id = summaries
 18751	            .into_iter()
 18752	            .map(|summary| (summary.id.clone(), summary))
 18753	            .collect();
 18754	        api::SessionListState {
 18755	            ids,
 18756	            by_id,
 18757	            phase: api::SessionListPhase::Ready,
 18758	            projections_by_session: HashMap::new(),
 18759	        }
 18760	    }
 18761	
 18762	    fn workspace(id: &str, path: &str, session_ids: &[&str]) -> workspace_api::WorkspaceView {
 18763	        workspace_api::WorkspaceView {
 18764	            workspace_id: id.to_owned(),
 18765	            path: path.to_owned(),
 18766	            title: id.to_owned(),
 18767	            session_ids: session_ids.iter().map(|id| (*id).to_owned()).collect(),
 18768	            created_at: "2026-01-01T00:00:00Z".to_owned(),
 18769	            updated_at: "2026-01-01T00:00:00Z".to_owned(),
 18770	        }
 18771	    }
 18772	
 18773	    fn workspace_snapshot(
 18774	        items: Vec<workspace_api::WorkspaceView>,
 18775	    ) -> workspace_api::WorkspaceSnapshot {
 18776	        workspace_api::WorkspaceSnapshot {
 18777	            items,
 18778	            archived_session_ids: Vec::new(),
 18779	            pinned_session_ids: Vec::new(),
 18780	            state: workspace_api::WorkspaceLoadState::Idle,
 18781	            phase: workspace_api::WorkspaceListPhase::Ready,
 18782	            error: None,
 18783	        }
 18784	    }
 18785	
 18786	    #[test]
 18787	    fn file_workspace_target_prefers_session_cwd_over_registered_membership() {
 18788	        let session_id = api::SessionId::new("session-a");
 18789	        let sessions = session_list(vec![session_summary("session-a", Some("/elsewhere"))]);
 18790	        let snapshot = workspace_snapshot(vec![workspace(
 18791	            "workspace-a",
 18792	            "/workspace-a",
 18793	            &["session-a"],
 18794	        )]);
 18795	
 18796	        assert_eq!(
 18797	            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
 18798	            FileWorkspaceTarget::Rooted {
 18799	                key: "cwd:/elsewhere".to_owned(),
 18800	                path: "/elsewhere".to_owned(),
 18801	            }
 18802	        );
 18803	    }
 18804	
 18805	    #[test]
 18806	    fn file_workspace_target_uses_registered_membership_without_session_cwd() {
 18807	        let session_id = api::SessionId::new("session-a");
 18808	        let sessions = session_list(vec![session_summary("session-a", None)]);
 18809	        let snapshot = workspace_snapshot(vec![workspace(
 18810	            "workspace-a",
 18811	            "/workspace-a",
 18812	            &["session-a"],
 18813	        )]);
 18814	
 18815	        assert_eq!(
 18816	            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
 18817	            FileWorkspaceTarget::Rooted {
 18818	                key: "workspace:workspace-a".to_owned(),
 18819	                path: "/workspace-a".to_owned(),
 18820	            }
 18821	        );
 18822	    }
 18823	
 18824	    #[test]
 18825	    fn file_workspace_target_uses_matching_workspace_for_unattached_cwd() {
 18826	        let session_id = api::SessionId::new("session-a");
 18827	        let sessions = session_list(vec![session_summary("session-a", Some("/workspace-a"))]);
 18828	        let snapshot = workspace_snapshot(vec![workspace("workspace-a", "/workspace-a", &[])]);
 18829	
 18830	        assert_eq!(
 18831	            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
 18832	            FileWorkspaceTarget::Rooted {
 18833	                key: "workspace:workspace-a".to_owned(),
 18834	                path: "/workspace-a".to_owned(),
 18835	            }
 18836	        );
 18837	    }
 18838	
 18839	    #[test]
 18840	    fn file_workspace_target_follows_session_cwd_outside_the_registry() {
 18841	        let session_id = api::SessionId::new("session-a");
 18842	        let sessions = session_list(vec![session_summary("session-a", Some("/session-cwd"))]);
 18843	        let snapshot = workspace_snapshot(vec![workspace("workspace-a", "/workspace-a", &[])]);
 18844	
 18845	        assert_eq!(
 18846	            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
 18847	            FileWorkspaceTarget::Rooted {
 18848	                key: "cwd:/session-cwd".to_owned(),
 18849	                path: "/session-cwd".to_owned(),
 18850	            }
 18851	        );
 18852	    }
 18853	
 18854	    #[test]
 18855	    fn file_workspace_target_prefers_projected_working_directory() {
 18856	        let session_id = api::SessionId::new("session-a");
 18857	        let mut sessions = session_list(vec![session_summary("session-a", Some("/original-cwd"))]);
 18858	        let mut values = BTreeMap::new();
 18859	        values.insert(
 18860	            "workingDirectory".to_owned(),
 18861	            serde_json::Value::String("/current-cwd".to_owned()),
 18862	        );
 18863	        sessions.projections_by_session.insert(
 18864	            session_id.clone(),
 18865	            api::SessionProjectionSnapshot {
 18866	                values,
 18867	                state: api::ProjectionLoadState::Ready,
 18868	                error: None,
 18869	            },
 18870	        );
 18871	        let snapshot = workspace_snapshot(Vec::new());
 18872	
 18873	        assert_eq!(
 18874	            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
 18875	            FileWorkspaceTarget::Rooted {
 18876	                key: "cwd:/current-cwd".to_owned(),
 18877	                path: "/current-cwd".to_owned(),
 18878	            }
 18879	        );
 18880	    }
 18881	
 18882	    #[test]
 18883	    fn file_workspace_target_waits_for_an_unknown_session_catalog_row() {
 18884	        let session_id = api::SessionId::new("session-a");
 18885	        let sessions = session_list(Vec::new());
 18886	        let snapshot = workspace_snapshot(Vec::new());
 18887	
 18888	        assert_eq!(
 18889	            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
 18890	            FileWorkspaceTarget::Unresolved
 18891	        );
 18892	    }
 18893	
 18894	    #[test]
 18895	    fn file_workspace_target_uses_manual_fallback_without_session_cwd() {
 18896	        let session_id = api::SessionId::new("session-a");
 18897	        let sessions = session_list(vec![session_summary("session-a", None)]);
 18898	        let snapshot = workspace_snapshot(Vec::new());
 18899	
 18900	        assert_eq!(
 18901	            file_workspace_target_for_session(Some(&snapshot), &sessions, None),
 18902	            FileWorkspaceTarget::Manual
 18903	        );
 18904	        assert_eq!(
 18905	            file_workspace_target_for_session(Some(&snapshot), &sessions, Some(&session_id)),
 18906	            FileWorkspaceTarget::Manual
 18907	        );
 18908	    }
 18909	
 18910	    #[test]
 18911	    fn file_workspace_target_uses_creation_hint_before_membership_arrives() {
 18912	        let session_id = api::SessionId::new("session-a");
 18913	        let sessions = session_list(vec![session_summary("session-a", None)]);
 18914	        let snapshot = workspace_snapshot(Vec::new());
 18915	        let hint = WorkspaceSessionHint {
 18916	            session_id: session_id.clone(),
 18917	            workspace_id: "workspace-a".to_owned(),
 18918	            path: "/workspace-a".to_owned(),
 18919	        };
 18920	
 18921	        assert_eq!(
 18922	            file_workspace_target_with_hint(
 18923	                Some(&hint),
 18924	                Some(&snapshot),
 18925	                &sessions,
 18926	                Some(&session_id),
 18927	            ),
 18928	            FileWorkspaceTarget::Rooted {
 18929	                key: "workspace:workspace-a".to_owned(),
 18930	                path: "/workspace-a".to_owned(),
 18931	            }
 18932	        );
 18933	    }
 18934	
 18935	    #[test]
 18936	    fn file_workspace_target_hint_yields_to_session_cwd() {
 18937	        let session_id = api::SessionId::new("session-a");
 18938	        let sessions = session_list(vec![session_summary("session-a", Some("/current-cwd"))]);
 18939	        let snapshot = workspace_snapshot(Vec::new());
 18940	        let hint = WorkspaceSessionHint {
 18941	            session_id: session_id.clone(),
 18942	            workspace_id: "workspace-a".to_owned(),
 18943	            path: "/workspace-a".to_owned(),
 18944	        };
 18945	
 18946	        assert_eq!(
 18947	            file_workspace_target_with_hint(
 18948	                Some(&hint),
 18949	                Some(&snapshot),
 18950	                &sessions,
 18951	                Some(&session_id),
 18952	            ),
 18953	            FileWorkspaceTarget::Rooted {
 18954	                key: "cwd:/current-cwd".to_owned(),
 18955	                path: "/current-cwd".to_owned(),
 18956	            }
 18957	        );
 18958	    }
 18959	
 18960	    #[test]
 18961	    fn session_list_projection_keeps_current_blank_visible_with_completed_same_title_row() {
 18962	        let completed_id = api::SessionId::new("session-completed");
 18963	        let blank_id = api::SessionId::new("session-blank");
 18964	        let mut completed = session_summary("session-completed", Some("/workspace-a"));
 18965	        completed.retained_by.insert("mainView".to_owned(), 1);
 18966	        let mut blank = session_summary("session-blank", Some("/workspace-a"));
 18967	        blank.blank = true;
 18968	        // Recency alone would put the completed row first; the current blank
 18969	        // placeholder still pins ahead of it exactly as the oracle tree does.
 18970	        completed.updated_at = 200;
 18971	        blank.updated_at = 100;
 18972	        let list = session_list(vec![completed, blank]);
 18973	
 18974	        let projected = ui_session_list(&list, Some(&blank_id));
 18975	
 18976	        assert_eq!(
 18977	            projected.main_session_id(),
 18978	            Some(&"session-blank".to_owned())
 18979	        );
 18980	        assert!(
 18981	            !projected
 18982	                .by_id
 18983	                .get(completed_id.as_str())
 18984	                .expect("completed row")
 18985	                .main_view_retained()
 18986	        );
 18987	        let workspaces = vec![ui_workspace_model::WorkspaceView {
 18988	            workspace_id: "workspace-a".to_owned(),
 18989	            path: "/workspace-a".to_owned(),
 18990	            title: "default-workspace".to_owned(),
 18991	            created_at: "2026-01-01T00:00:00Z".to_owned(),
 18992	            session_ids: vec!["session-completed".to_owned(), "session-blank".to_owned()],
 18993	        }];
 18994	        let groups = dsh_client_ui_workspace::units::u163a::tree::derive_groups(
 18995	            &projected,
 18996	            &workspaces,
 18997	            &dsh_client_ui_workspace::units::u163a::tree::SessionRowState::default(),
 18998	            &ui_workspace_model::SessionStatuses::new(),
 18999	            &dsh_client_ui_workspace::units::u163a::tree::TreeView {
 19000	                expanded_groups: vec!["workspace-a".to_owned()],
 19001	                ungrouped_order: None,
 19002	            },
 19003	        );
 19004	        assert_eq!(groups[0].session_count, 2);
 19005	        let rows = groups[0]
 19006	            .sessions
 19007	            .iter()
 19008	            .map(|row| (row.id.as_str(), row.blank))
 19009	            .collect::<Vec<_>>();
 19010	        assert_eq!(
 19011	            rows,
 19012	            vec![("session-blank", true), ("session-completed", false)]
 19013	        );
 19014	    }
 19015	
 19016	    fn unsupported_remote<T>() -> api::RemoteResult<T> {
 19017	        Err(api::RemoteFailure::internal("unsupported test remote"))
 19018	    }
 19019	
 19020	    #[derive(Default)]
 19021	    struct RecordingSessionNamespace {
 19022	        prompt: std::sync::Mutex<Option<api::SessionPromptRequest>>,
 19023	    }
 19024	
 19025	    #[async_trait]
 19026	    impl api::SessionNamespace for RecordingSessionNamespace {
 19027	        async fn prompt(
 19028	            &self,
 19029	            request: api::SessionPromptRequest,
 19030	            _signal: Option<api::CancelToken>,
 19031	        ) -> api::RemoteResult<api::SessionPromptValue> {
 19032	            *self.prompt.lock().expect("prompt lock poisoned") = Some(request);
 19033	            Ok(api::SessionPromptValue { accepted: true })
 19034	        }
 19035	
 19036	        async fn attachment(
 19037	            &self,
 19038	            _request: api::SessionAttachmentRequest,
 19039	        ) -> api::RemoteResult<api::SessionAttachmentValue> {
 19040	            unsupported_remote()
 19041	        }
 19042	
 19043	        async fn update_queue(
 19044	            &self,
 19045	            _request: api::SessionUpdateQueueRequest,
 19046	        ) -> api::RemoteResult<api::SessionUpdateQueueValue> {
 19047	            unsupported_remote()
 19048	        }
 19049	
 19050	        async fn cancel(
 19051	            &self,
 19052	            _request: api::SessionCancelRequest,
 19053	        ) -> api::RemoteResult<api::SessionCancelValue> {
 19054	            unsupported_remote()
 19055	        }
 19056	
 19057	        async fn rename(
 19058	            &self,
 19059	            _request: api::SessionRenameRequest,
 19060	        ) -> api::RemoteResult<api::SessionRenameValue> {
 19061	            unsupported_remote()
 19062	        }
 19063	
 19064	        async fn list(
 19065	            &self,
 19066	            _request: api::SessionListRequest,
 19067	        ) -> api::RemoteResult<api::SessionListValue> {
 19068	            unsupported_remote()
 19069	        }
 19070	
 19071	        async fn search(
 19072	            &self,
 19073	            _request: api::SessionSearchRequest,
 19074	            _signal: Option<api::CancelToken>,
 19075	        ) -> api::RemoteResult<api::SessionSearchValue> {
 19076	            unsupported_remote()
 19077	        }
 19078	
 19079	        async fn create(
 19080	            &self,
 19081	            _request: api::SessionCreateRequest,
 19082	        ) -> api::RemoteResult<api::SessionCreateValue> {
 19083	            unsupported_remote()
 19084	        }
 19085	
 19086	        async fn fork(
 19087	            &self,
 19088	            _request: api::SessionForkRequest,
 19089	        ) -> api::RemoteResult<api::SessionForkValue> {
 19090	            unsupported_remote()
 19091	        }
 19092	
 19093	        async fn projections(
 19094	            &self,
 19095	            _request: api::SessionProjectionsRequest,
 19096	            _signal: Option<api::CancelToken>,
 19097	        ) -> api::RemoteResult<Option<api::SessionProjectionsValue>> {
 19098	            unsupported_remote()
 19099	        }
 19100	    }
 19101	
 19102	    struct UnusedSubagents;
 19103	
 19104	    #[async_trait]
 19105	    impl api::SubagentsNamespace for UnusedSubagents {
 19106	        async fn prompt(
 19107	            &self,
 19108	            _request: api::remote::SubagentPromptRequest,
 19109	            _signal: Option<api::CancelToken>,
 19110	        ) -> api::RemoteResult<()> {
 19111	            unsupported_remote()
 19112	        }
 19113	
 19114	        async fn interrupt_by_user(
 19115	            &self,
 19116	            _child_session_id: api::SessionId,
 19117	        ) -> api::RemoteResult<()> {
 19118	            unsupported_remote()
 19119	        }
 19120	    }
 19121	
 19122	    struct UnusedCommands;
 19123	
 19124	    #[async_trait]
 19125	    impl api::CommandsNamespace for UnusedCommands {
 19126	        async fn execute(
 19127	            &self,
 19128	            _session_id: api::SessionId,
 19129	            _line: String,
 19130	            _args: Vec<Value>,
 19131	        ) -> api::RemoteResult<Option<Value>> {
 19132	            unsupported_remote()
 19133	        }
 19134	    }
 19135	
 19136	    struct UnusedEventStream;
 19137	
 19138	    #[async_trait]
 19139	    impl api::SessionEventStream for UnusedEventStream {
 19140	        async fn open(&self, _options: api::remote::SessionPageOptions) -> api::RemoteResult<()> {
 19141	            unsupported_remote()
 19142	        }
 19143	
 19144	        async fn prepend(
 19145	            &self,
 19146	            _options: api::remote::SessionPrependOptions,
 19147	        ) -> api::RemoteResult<()> {
 19148	            unsupported_remote()
 19149	        }
 19150	
 19151	        fn buffer_older(
 19152	            &self,
 19153	            _entries: Vec<api::SessionEventLikeEntry>,
 19154	            _first_seq: i64,
 19155	            _has_more: bool,
 19156	        ) {
 19157	        }
 19158	
 19159	        fn restart(&self) {}
 19160	
 19161	        async fn dispose(&self) {}
 19162	    }
 19163	
 19164	    struct UnusedEventStreams;
 19165	
 19166	    impl api::SessionEventStreamFactory for UnusedEventStreams {
 19167	        fn create(
 19168	            &self,
 19169	            _address: api::SessionAddress,
 19170	            _publish: api::remote::JournalListener,
 19171	            _failed: api::remote::StreamFailureListener,
 19172	        ) -> Arc<dyn api::SessionEventStream> {
 19173	            Arc::new(UnusedEventStream)
 19174	        }
 19175	    }
 19176	
 19177	    struct ReplayEventStream {
 19178	        publish: api::remote::JournalListener,
 19179	        entry: api::SessionWireEvent,
 19180	        disposed: Arc<AtomicU64>,
 19181	    }
 19182	
 19183	    #[async_trait]
 19184	    impl api::SessionEventStream for ReplayEventStream {
 19185	        async fn open(&self, _options: api::remote::SessionPageOptions) -> api::RemoteResult<()> {
 19186	            (self.publish)(api::remote::SessionJournalChange::Replace {
 19187	                entries: vec![api::SessionEventLikeEntry::Event(self.entry.clone())],
 19188	                has_more: false,
 19189	                projections: None,
 19190	                assistant_stream: None,
 19191	            });
 19192	            Ok(())
 19193	        }
 19194	
 19195	        async fn prepend(
 19196	            &self,
 19197	            _options: api::remote::SessionPrependOptions,
 19198	        ) -> api::RemoteResult<()> {
 19199	            unsupported_remote()
 19200	        }
 19201	
 19202	        fn buffer_older(
 19203	            &self,
 19204	            _entries: Vec<api::SessionEventLikeEntry>,
 19205	            _first_seq: i64,
 19206	            _has_more: bool,
 19207	        ) {
 19208	        }
 19209	
 19210	        fn restart(&self) {}
 19211	
 19212	        async fn dispose(&self) {
 19213	            self.disposed.fetch_add(1, Ordering::SeqCst);
 19214	        }
 19215	    }
 19216	
 19217	    struct ReplayEventStreams {
 19218	        entry: api::SessionWireEvent,
 19219	        disposed: Arc<AtomicU64>,
 19220	    }
 19221	
 19222	    impl api::SessionEventStreamFactory for ReplayEventStreams {
 19223	        fn create(
 19224	            &self,
 19225	            _address: api::SessionAddress,
 19226	            publish: api::remote::JournalListener,
 19227	            _failed: api::remote::StreamFailureListener,
 19228	        ) -> Arc<dyn api::SessionEventStream> {
 19229	            Arc::new(ReplayEventStream {
 19230	                publish,
 19231	                entry: self.entry.clone(),
 19232	                disposed: Arc::clone(&self.disposed),
 19233	            })
 19234	        }
 19235	    }
 19236	
 19237	    fn replay_wire_event() -> api::SessionWireEvent {
 19238	        api::SessionWireEvent {
 19239	            event_type: "user/message".to_owned(),
 19240	            seq: 10,
 19241	            time: 1000,
 19242	            data: json!({
 19243	                "turn": 1,
 19244	                "step": 1,
 19245	                "message": {
 19246	                    "role": "user",
 19247	                    "content": [{"type":"text","text":"restored user prompt"}],
 19248	                    "id": "user-1"
 19249	                }
 19250	            }),
 19251	            ignorable: None,
 19252	            source_event_seqs: None,
 19253	            surface_op: Some(json!("append")),
 19254	        }
 19255	    }
 19256	
 19257	    #[tokio::test]
 19258	    async fn composer_prompt_admission_sends_registered_echo_identity_and_text() {
 19259	        let namespace = Arc::new(RecordingSessionNamespace::default());
 19260	        let session = api::Session::new(
 19261	            api::SessionId::new("session-a"),
 19262	            api::SessionRemotes {
 19263	                session: namespace.clone(),
 19264	                subagents: Arc::new(UnusedSubagents),
 19265	                commands: Arc::new(UnusedCommands),
 19266	                event_streams: Arc::new(UnusedEventStreams),
 19267	            },
 19268	            api::SessionOptions::default(),
 19269	        );
 19270	        let mut runtime = ChatRuntime::default();
 19271	        runtime.session = Some(session.clone());
 19272	        runtime.session_generation = 1;
 19273	        let submission = runtime
 19274	            .begin_text_submission("hello host".to_owned(), PromptMode::Queue, None)
 19275	            .expect("connected runtime accepts a composer submission");
 19276	
 19277	        let result = submit_composer_prompt(&submission)
 19278	            .await
 19279	            .expect("composer prompt admission succeeds");
 19280	
 19281	        assert!(result.accepted);
 19282	        let request = namespace
 19283	            .prompt
 19284	            .lock()
 19285	            .expect("prompt lock poisoned")
 19286	            .clone()
 19287	            .expect("Session prompt reached the remote namespace");
 19288	        assert_eq!(request.request_id, submission.request_id);
 19289	        assert_eq!(request.session_id, api::SessionId::new("session-a"));
 19290	        assert_eq!(request.mode, PromptMode::Queue);
 19291	        assert_eq!(
 19292	            request.content,
 19293	            vec![api::PromptContentPart::Text {
 19294	                text: "hello host".to_owned()
 19295	            }]
 19296	        );
 19297	        assert!(session.snapshot().prompt_attempted);
 19298	    }
 19299	
 19300	    #[tokio::test]
 19301	    async fn recent_view_retention_survives_main_reference_release() {
 19302	        let namespace = Arc::new(RecordingSessionNamespace::default());
 19303	        let sessions = ClientSessions::new(api::SessionRemotes {
 19304	            session: namespace,
 19305	            subagents: Arc::new(UnusedSubagents),
 19306	            commands: Arc::new(UnusedCommands),
 19307	            event_streams: Arc::new(UnusedEventStreams),
 19308	        });
 19309	        let session_id = api::SessionId::new("session-a");
 19310	        sessions.handle_session_added(api::SessionSummary {
 19311	            agent_available: true,
 19312	            format_status: None,
 19313	            session_id: session_id.clone(),
 19314	            updated_at: 1,
 19315	            running: false,
 19316	            blank: false,
 19317	            parent_session_id: None,
 19318	            origin: None,
 19319	            cwd: Some("/workspace-a".to_owned()),
 19320	            projections: None,
 19321	        });
 19322	        let main = sessions
 19323	            .retain(
 19324	                SessionTarget::Session(session_id.clone()),
 19325	                "mainView",
 19326	                vec!["conversation".to_owned()],
 19327	                Some(true),
 19328	                None,
 19329	            )
 19330	            .expect("main reference is retained");
 19331	        let recent = retain_recent_session_view(&sessions, None, &session_id)
 19332	            .expect("nonblank Session receives a recent-view reference");
 19333	
 19334	        main.release();
 19335	
 19336	        let retained = sessions.retain_info(&session_id);
 19337	        assert_eq!(retained.reference_count, 1);
 19338	        assert_eq!(retained.connection_count, 1);
 19339	        assert_eq!(retained.retained_by.get("recentViews"), Some(&1));
 19340	        assert!(retained.retained_facets.is_empty());
 19341	        drop(recent);
 19342	    }
 19343	
 19344	    #[tokio::test]
 19345	    async fn recent_view_retention_keeps_replayed_history_available_for_reselection() {
 19346	        let disposed = Arc::new(AtomicU64::new(0));
 19347	        let sessions = ClientSessions::new(api::SessionRemotes {
 19348	            session: Arc::new(RecordingSessionNamespace::default()),
 19349	            subagents: Arc::new(UnusedSubagents),
 19350	            commands: Arc::new(UnusedCommands),
 19351	            event_streams: Arc::new(ReplayEventStreams {
 19352	                entry: replay_wire_event(),
 19353	                disposed: Arc::clone(&disposed),
 19354	            }),
 19355	        });
 19356	        let session_id = api::SessionId::new("session-a");
 19357	        sessions.handle_session_added(api::SessionSummary {
 19358	            agent_available: true,
 19359	            format_status: None,
 19360	            session_id: session_id.clone(),
 19361	            updated_at: 1,
 19362	            running: false,
 19363	            blank: false,
 19364	            parent_session_id: None,
 19365	            origin: None,
 19366	            cwd: Some("/workspace-a".to_owned()),
 19367	            projections: None,
 19368	        });
 19369	        let main = sessions
 19370	            .retain(
 19371	                SessionTarget::Session(session_id.clone()),
 19372	                "mainView",
 19373	                vec!["conversation".to_owned()],
 19374	                Some(true),
 19375	                None,
 19376	            )
 19377	            .expect("main reference is retained");
 19378	        let binding = main.ready().await.expect("history replay opens");
 19379	        assert_eq!(binding.event_source.snapshot().entries.len(), 1);
 19380	        let recent = retain_recent_session_view(&sessions, None, &session_id)
 19381	            .expect("nonblank Session receives a recent-view reference");
 19382	
 19383	        main.release();
 19384	        tokio::time::sleep(Duration::from_millis(20)).await;
 19385	
 19386	        assert_eq!(
 19387	            binding.event_source.snapshot().entries.len(),
 19388	            1,
 19389	            "recentViews must preserve the replayed window for reselection"
 19390	        );
 19391	        assert_eq!(disposed.load(Ordering::SeqCst), 0);
 19392	
 19393	        drop(recent);
 19394	        for _ in 0..20 {
 19395	            if disposed.load(Ordering::SeqCst) != 0 {
 19396	                break;
 19397	            }
 19398	            tokio::time::sleep(Duration::from_millis(5)).await;
 19399	        }
 19400	        assert_eq!(disposed.load(Ordering::SeqCst), 1);
 19401	    }
 19402	
 19403	    #[test]
 19404	    fn live_wire_system_message_follows_native_transcript_assembler_path_as_typed_prompt() {
 19405	        let wire = api::SessionWireEvent {
 19406	            event_type: "system/message".to_owned(),
 19407	            seq: 10,
 19408	            time: 1000,
 19409	            data: json!({
 19410	                "turn": 1,
 19411	                "step": 1,
 19412	                "message": {
 19413	                    "role": "system",
 19414	                    "content": [
 19415	                        {"type":"text","text":" first system "},
 19416	                        {"type":"text","text":"second paragraph"}
 19417	                    ],
 19418	                    "source": {"provider":"nvidia-nim","model":"nemotron"},
 19419	                    "id": "system-1"
 19420	                }
 19421	            }),
 19422	            ignorable: None,
 19423	            source_event_seqs: None,
 19424	            surface_op: Some(json!("append")),
 19425	        };
 19426	        let entries = vec![api::SessionEventLikeEntry::Event(wire)];
 19427	        let mut assembler = BrowserTranscriptAssembler::new();
 19428	        assembler.replace(entries.iter().map(runtime_event));
 19429	        let snapshot = assembler.snapshot();
 19430	
 19431	        assert!(
 19432	            snapshot.rows.iter().any(|row| matches!(
 19433	                row,
 19434	                BrowserTranscriptRow::Surface(row)
 19435	                    if row.kind == "system-prompt" && !row.unknown_append_surface
 19436	            )),
 19437	            "native runtime wire conversion must type the exact append system/message shape: {:?}",
 19438	            snapshot.rows
 19439	        );
 19440	        assert!(
 19441	            !snapshot.rows.iter().any(|row| matches!(
 19442	                row,
 19443	                BrowserTranscriptRow::Surface(row)
 19444	                    if row.kind == "system/message" || row.unknown_append_surface
 19445	            )),
 19446	            "system/message must never reach the unknown surface fallback: {:?}",
 19447	            snapshot.rows
 19448	        );
 19449	    }
 19450	}
 19451	
 19452	#[cfg(test)]
 19453	mod conversation_shell_phase_tests {
 19454	    use super::*;
 19455	
 19456	    #[test]
 19457	    fn completed_session_reselection_is_active_before_replay_rows_arrive() {
 19458	        assert_eq!(
 19459	            conversation_shell_phase(
 19460	                true,
 19461	                None,
 19462	                None,
 19463	                None,
 19464	                false,
 19465	                None,
 19466	                true,
 19467	                Some(false),
 19468	                false
 19469	            ),
 19470	            ConversationShellPhase::Active
 19471	        );
 19472	    }
 19473	
 19474	    #[test]
 19475	    fn loading_session_with_unknown_blankness_is_settling_not_hero() {
 19476	        assert_eq!(
 19477	            conversation_shell_phase(
 19478	                true,
 19479	                Some(true),
 19480	                None,
 19481	                None,
 19482	                false,
 19483	                Some(api::OpenState::Loading),
 19484	                false,
 19485	                None,
 19486	                false,
 19487	            ),
 19488	            ConversationShellPhase::Settling
 19489	        );
 19490	        assert_eq!(
 19491	            conversation_shell_phase(true, None, None, None, false, None, true, None, false),
 19492	            ConversationShellPhase::Settling
 19493	        );
 19494	    }
 19495	
 19496	    #[test]
 19497	    fn genuinely_blank_session_and_absent_session_are_the_only_hero_states() {
 19498	        assert_eq!(
 19499	            conversation_shell_phase(
 19500	                true,
 19501	                Some(true),
 19502	                None,
 19503	                None,
 19504	                false,
 19505	                Some(api::OpenState::Open),
 19506	                false,
 19507	                Some(true),
 19508	                false,
 19509	            ),
 19510	            ConversationShellPhase::Hero
 19511	        );
 19512	        assert_eq!(
 19513	            conversation_shell_phase(false, None, None, None, false, None, false, None, false),
 19514	            ConversationShellPhase::Hero
 19515	        );
 19516	    }
 19517	
 19518	    #[test]
 19519	    fn restored_rows_prompt_attempt_and_running_state_preclude_hero() {
 19520	        for (prompt_attempted, running, rows) in [
 19521	            (true, false, false),
 19522	            (false, true, false),
 19523	            (false, false, true),
 19524	        ] {
 19525	            assert_eq!(
 19526	                conversation_shell_phase(
 19527	                    true,
 19528	                    Some(true),
 19529	                    None,
 19530	                    Some(prompt_attempted),
 19531	                    running,
 19532	                    Some(api::OpenState::Open),
 19533	                    false,
 19534	                    Some(true),
 19535	                    rows,
 19536	                ),
 19537	                ConversationShellPhase::Active
 19538	            );
 19539	        }
 19540	    }
 19541	}
 19542	
 19543	#[cfg(test)]
 19544	mod composer_placeholder_tests {
 19545	    use super::*;
 19546	
 19547	    #[test]
 19548	    fn completed_session_reselection_uses_session_placeholder_before_replay() {
 19549	        assert_eq!(
 19550	            composer_placeholder_mode(true, None, None, Some(false), false),
 19551	            ComposerPlaceholderMode::Session
 19552	        );
 19553	    }
 19554	
 19555	    #[test]
 19556	    fn loading_session_with_unknown_blankness_does_not_use_hero_copy() {
 19557	        assert_eq!(
 19558	            composer_placeholder_mode(true, Some(true), Some(api::OpenState::Loading), None, false,),
 19559	            ComposerPlaceholderMode::Session
 19560	        );
 19561	    }
 19562	
 19563	    #[test]
 19564	    fn restored_rows_keep_session_placeholder_even_if_blank_state_is_stale() {
 19565	        assert_eq!(
 19566	            composer_placeholder_mode(
 19567	                true,
 19568	                Some(true),
 19569	                Some(api::OpenState::Open),
 19570	                Some(true),
 19571	                true,
 19572	            ),
 19573	            ComposerPlaceholderMode::Session
 19574	        );
 19575	    }
 19576	
 19577	    #[test]
 19578	    fn genuinely_blank_new_session_keeps_hero_placeholder() {
 19579	        assert_eq!(
 19580	            composer_placeholder_mode(
 19581	                true,
 19582	                Some(true),
 19583	                Some(api::OpenState::Open),
 19584	                Some(true),
 19585	                false,
 19586	            ),
 19587	            ComposerPlaceholderMode::Hero
 19588	        );
 19589	        assert_eq!(
 19590	            composer_placeholder_mode(false, None, None, None, false),
 19591	            ComposerPlaceholderMode::Hero
 19592	        );
 19593	    }
 19594	
 19595	    #[test]
 19596	    fn live_nonblank_session_wins_during_reselection() {
 19597	        assert_eq!(
 19598	            composer_placeholder_mode(
 19599	                true,
 19600	                Some(false),
 19601	                Some(api::OpenState::Open),
 19602	                Some(true),
 19603	                false,
 19604	            ),
 19605	            ComposerPlaceholderMode::Session
 19606	        );
 19607	    }
 19608	}
 19609	
 19610	#[cfg(test)]
 19611	mod terminal_shell_bounds_tests {
 19612	    use super::*;
 19613	
 19614	    fn shell(name: &str, bytes: usize) -> HostTerminalShell {
 19615	        HostTerminalShell {
 19616	            path: format!("/bin/{name}"),
 19617	            args: vec!["x".repeat(bytes)],
 19618	            name: name.into(),
 19619	        }
 19620	    }
 19621	
 19622	    #[test]
 19623	    fn shell_discovery_is_count_bounded() {
 19624	        let shells = (0..MAX_TERMINAL_SHELLS + 8)
 19625	            .map(|index| shell(&index.to_string(), 1))
 19626	            .collect();
 19627	        assert_eq!(bounded_terminal_shells(shells).len(), MAX_TERMINAL_SHELLS);
 19628	    }
 19629	
 19630	    #[test]
 19631	    fn shell_discovery_is_byte_bounded_without_splitting_entries() {
 19632	        let shells = vec![
 19633	            shell("first", 40 * 1024),
 19634	            shell("second", 30 * 1024),
 19635	            shell("third", 1),
 19636	        ];
 19637	        let bounded = bounded_terminal_shells(shells);
 19638	        assert_eq!(
 19639	            bounded
 19640	                .iter()
 19641	                .map(|shell| shell.name.as_str())
 19642	                .collect::<Vec<_>>(),
 19643	            ["first", "third"]
 19644	        );
 19645	        assert!(
 19646	            bounded.iter().map(terminal_shell_bytes).sum::<usize>()
 19647	                <= MAX_TERMINAL_SHELL_TEXT_BYTES
 19648	        );
 19649	    }
 19650	}
 19651	
 19652	#[cfg(test)]
 19653	mod transcript_turn_process_tests {
 19654	    use super::*;
 19655	
 19656	    #[test]
 19657	    fn completed_turn_status_anchors_at_turn_start_before_process_rows() {
 19658	        let rows = completed_turn_rows(
 19659	            &[CompletedTurnEvidence {
 19660	                turn: 1,
 19661	                seq: 42,
 19662	                start_seq: Some(7),
 19663	                process_seq: Some(7),
 19664	                start_time_ms: Some(1_000),
 19665	                end_time_ms: 49_000,
 19666	                reason: Some(NativeTurnEndReason::Completed),
 19667	            }],
 19668	            &[],
 19669	            Locale::En,
 19670	        );
 19671	        assert_eq!(rows.len(), 1);
 19672	        assert_eq!(rows[0].seq(), 7);
 19673	    }
 19674	}
