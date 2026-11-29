     1	//! GPUI rendering of the workspace/session browsing region filling the sidebar
     2	//! shell's `sidebar.workspaces` hole, ported from `rows/WorkspaceBrowser.tsx`
     3	//! and `rows/WorkspaceBrowser.module.css`.
     4	//!
     5	//! Wide state renders the full browser: section header (title + view options +
     6	//! add workspace), search, the grouped tree or flat list. Rail state renders
     7	//! the two region icons as 36px controls. Adding raises the directory flow
     8	//! with no menu in between; the flow itself and the workspace dialogs are
     9	//! composed by the integrator (see the unit README notes in `mod.rs`).
    10	//!
    11	//! Pointer-driven reordering is native: press-and-move starts a row drag,
    12	//! half-height hover zones inside compatible rows carry the insertion marker,
    13	//! and releasing commits the last marker — the same hit semantics the web
    14	//! version implements with HTML5 drag events.
    15	
    16	use std::collections::{HashMap, HashSet};
    17	use std::time::Duration;
    18	
    19	use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
    20	use dsh_ui_prelude::icons::{IconWeight, icon_asset_path};
    21	use dsh_ui_prelude::metrics::{radius, sidebar};
    22	use dsh_ui_prelude::{
    23	    ActiveTheme, Catalog, FocusRing, Locale, div,
    24	    gpui::{
    25	        self, AnimationExt, AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle,
    26	        Focusable, IntoElement, MouseButton, Render, ScrollHandle, SharedString, Subscription,
    27	        Timer, Transformation, Visibility, Window, prelude::*, px, radians, relative, svg,
    28	    },
    29	    icon,
    30	};
    31	
    32	use crate::units::u163a::locales::{WorkspaceCopy, workspace_copy};
    33	use crate::units::u163a::model::SessionSummary;
    34	use crate::units::u163a::model::{
    35	    ContentSearchPage, SessionId, SessionListState, SessionStatuses, WorkspaceId, WorkspaceView,
    36	};
    37	use crate::units::u163a::stores::SessionGroupBy;
    38	use crate::units::u163a::text_search::TextSearchIndex;
    39	use crate::units::u163a::tree::{
    40	    ArchivedFilter, FLAT_SESSION_ORDER_KEY, GroupNode, SessionNode, SessionOrderBy,
    41	    SessionRowState, TreeView, UNGROUPED_KEY, derive_flat, derive_groups, derive_search_results,
    42	    session_search_index,
    43	};
    44	use crate::units::u163c::menus::{SessionMenuAction, SessionMenuContext, resolve_session_menu};
    45	use crate::units::u165c::browser_state::BrowserChrome;
    46	use crate::units::u165c::drag::{
    47	    DragOver, DragState, DropHalf, WorkspaceDragOver, WorkspaceDragState, normalize_half,
    48	    resolve_workspace_drop, session_drag_order,
    49	};
    50	use crate::units::u165c::menu::{
    51	    ViewMenuPick, ViewMenuRow, archived_filter_menu_id, group_by_menu_id, interpret_menu_selection,
    52	    order_by_menu_id, view_menu_icon, view_menu_label_key, view_menu_rows,
    53	};
    54	use crate::units::u165c::ordering::{
    55	    OrderingInputs, active_session_orders, ancestor_chain, children_by_parent,
    56	    current_group_needs_expansion, expanded_groups, groups_to_expand_for_reveal,
    57	    ordered_flat_sessions, ordered_ungrouped_sessions, ordered_workspace_sessions,
    58	    reveal_group as compute_reveal_group, under_folded_ancestor, ungrouped_member_ids,
    59	    within_group, workspace_parents,
    60	};
    61	use crate::units::u165c::search::{
    62	    RemoteSearchState, RemoteSearchStatus, complete_remote_search, fail_remote_search,
    63	};
    64	use crate::units::u165c::watermark::{
    65	    EXPAND_SLIDE_MS, SEARCH_DEBOUNCE_MS, SESSION_WATERMARK_BASE, WatermarkLedger, WatermarkedRows,
    66	    required_watermark, watermark_rows,
    67	};
    68	
    69	/// Everything the integrator publishes into the region. The projection mirrors
    70	/// the owner/share/store/inject props of the TypeScript component.
    71	#[derive(Clone, Debug, Default, PartialEq)]
    72	pub struct BrowserSnapshot {
    73	    /// Wide shell state; `false` is the collapsed rail.
    74	    pub wide: bool,
    75	    /// A panel is active in the main view, so no session is "current".
    76	    pub panel_active: bool,
    77	    pub list: SessionListState,
    78	    pub statuses: SessionStatuses,
    79	    /// Workspaces in Host group order with display titles already resolved.
    80	    pub workspaces: Vec<WorkspaceView>,
    81	    /// The workspace stream has a complete Host baseline.
    82	    pub workspace_ready: bool,
    83	    /// The workspace stream phase is `ready` (regardless of the loading
    84	    /// state): the `workspacePhase` gate of the ordering effects.
    85	    pub workspace_phase_ready: bool,
    86	    pub archived_session_ids: Vec<SessionId>,
    87	    pub pinned_session_ids: Vec<SessionId>,
    88	    pub group_by: SessionGroupBy,
    89	    pub order_by: SessionOrderBy,
    90	    pub archived_filter: ArchivedFilter,
    91	    pub group_expansion: HashMap<String, bool>,
    92	    pub session_order_by_account: HashMap<String, Vec<SessionId>>,
    93	    /// The directory-flow hole has a picking affordance mounted.
    94	    pub directory_flow_available: bool,
    95	    pub search_result_limit: usize,
    96	    /// Shell shortcut search-request counter; bumps request search focus.
    97	    pub search_request: u64,
    98	    /// Host account home for POSIX hover-path abbreviation.
    99	    pub home: Option<String>,
   100	    /// Access snapshots per Workspace, keyed by remote endpoint (`workspace/rename`,
   101	    /// `workspace/delete`, `workspace/insertBefore`, `session/create`). Owner-only
   102	    /// native shells publish `true`; a missing entry is a refusal exactly like the
   103	    /// TypeScript remote-access source snapshot.
   104	    pub workspace_access: HashMap<WorkspaceId, HashMap<String, bool>>,
   105	    /// Access snapshots per Session, keyed by remote endpoint (`session/rename`,
   106	    /// `workspace/insertSessionBefore`, pin/archive/fork endpoints).
   107	    pub session_access: HashMap<SessionId, HashMap<String, bool>>,
   108	    /// Whether the Host can hand workspace paths to a native desktop file manager.
   109	    pub file_manager_available: bool,
   110	    /// Whether the macOS Finder association is present; controls the exact
   111	    /// `Show in Finder` vs `Show in folder` label.
   112	    pub finder_available: bool,
   113	    /// Shortcut keys display/aria strings.
   114	    pub search_shortcut_keys: Option<SharedString>,
   115	    pub add_shortcut_keys: Option<SharedString>,
   116	}
   117	
   118	/// Intents the region raises; the integrator applies them against the
   119	/// controllers and publishes a fresh snapshot.
   120	#[derive(Clone, Debug, PartialEq)]
   121	pub enum WorkspaceBrowserEvent {
   122	    OpenSession(SessionId),
   123	    /// An archived session was activated: explain instead of navigating.
   124	    NotifyArchivedNotOpenable,
   125	    SetGroupExpanded {
   126	        key: String,
   127	        expanded: bool,
   128	    },
   129	    /// Save a drag order; implies switching the account ordering to Manual.
   130	    SetSessionOrder {
   131	        account_key: String,
   132	        order: Vec<String>,
   133	    },
   134	    InsertWorkspaceBefore {
   135	        workspace_id: WorkspaceId,
   136	        anchor: Option<WorkspaceId>,
   137	    },
   138	    StartSession(WorkspaceId),
   139	    RequestSearch,
   140	    RequestAddWorkspace,
   141	    CloseAddWorkspace,
   142	    ExpandSidebar,
   143	    /// The debounce fired; run the Host content search for this query.
   144	    RemoteSearchRequested(String),
   145	    UnarchiveSession(SessionId),
   146	    ArchiveSession(SessionId),
   147	    PinSession(SessionId),
   148	    UnpinSession(SessionId),
   149	    /// Context-menu copy entry: write the Session id to the clipboard.
   150	    CopySessionId(SessionId),
   151	    /// Context-menu fork entry: branch the Session at its latest completed turn.
   152	    ForkSession(SessionId),
   153	    /// Workspace context-menu rename entry.
   154	    RenameWorkspaceRequest {
   155	        workspace_id: WorkspaceId,
   156	        display_title: String,
   157	    },
   158	    /// Workspace context-menu delete entry.
   159	    DeleteWorkspaceRequest {
   160	        workspace_id: WorkspaceId,
   161	        display_title: String,
   162	    },
   163	    /// Workspace context-menu reveal entry (`Show in Finder`/`Show in folder`).
   164	    RevealWorkspace {
   165	        workspace_id: WorkspaceId,
   166	        path: String,
   167	    },
   168	    RenameSessionRequest {
   169	        session_id: SessionId,
   170	        current_title: String,
   171	    },
   172	    SetGroupBy(SessionGroupBy),
   173	    SetOrderBy(SessionOrderBy),
   174	    SetArchivedFilter(ArchivedFilter),
   175	    /// Persist the account keys the browser currently renders.
   176	    RetainAccountKeys(Vec<String>),
   177	    /// Blank-pinning preservation sync of complete account orders.
   178	    SyncSessionOrders(HashMap<String, Vec<String>>),
   179	}
   180	
   181	impl EventEmitter<WorkspaceBrowserEvent> for WorkspaceBrowser {}
   182	
   183	#[derive(Clone)]
   184	struct PendingDrag {
   185	    account_key: String,
   186	    session_id: SessionId,
   187	    pinned: bool,
   188	    origin_y: f32,
   189	}
   190	
   191	#[derive(Clone)]
   192	struct PendingWorkspaceDrag {
   193	    workspace_id: WorkspaceId,
   194	    origin_y: f32,
   195	}
   196	
   197	/// The native browsing region. Data snapshots are immutable inputs; every
   198	/// mutation leaves as an intent event.
   199	pub struct WorkspaceBrowser {
   200	    copy: WorkspaceCopy,
   201	    snapshot: BrowserSnapshot,
   202	    chrome: BrowserChrome,
   203	    watermarks: WatermarkLedger,
   204	    remote: RemoteSearchState,
   205	    remote_input: String,
   206	    search_generation: u64,
   207	    search_input: Entity<ComposerInput>,
   208	    scroll: ScrollHandle,
   209	    menu_open: bool,
   210	    session_menu: Option<String>,
   211	    workspace_menu: Option<(String, gpui::Point<gpui::Pixels>)>,
   212	    workspace_hover: Option<String>,
   213	    workspace_hover_generation: u64,
   214	    workspace_hover_copied: Option<String>,
   215	    workspace_copy_feedback_generation: u64,
   216	    drag: Option<DragState>,
   217	    pending_drag: Option<PendingDrag>,
   218	    workspace_drag: Option<WorkspaceDragState>,
   219	    pending_workspace_drag: Option<PendingWorkspaceDrag>,
   220	    add_focus: FocusHandle,
   221	    view_options_focus: FocusHandle,
   222	    search_button_focus: FocusHandle,
   223	    clear_focus: FocusHandle,
   224	    pending_focus_search: bool,
   225	    expand_timer_generation: u64,
   226	    _subscriptions: Vec<Subscription>,
   227	}
   228	
   229	const DRAG_THRESHOLD: f32 = 4.0;
   230	/// Inter-row vertical spacing (`margin-top: 2px` in the module CSS).
   231	const ROW_GAP: f32 = 2.0;
   232	/// Tree row height in the sidebar list.
   233	const ROW_HEIGHT: f32 = 32.0;
   234	/// Depth indent per workspace-tree level (`--dsh-workspace-indent`).
   235	const TREE_INDENT: f32 = 12.0;
   236	
   237	fn access_allowed(rows: &HashMap<String, HashMap<String, bool>>, id: &str, endpoint: &str) -> bool {
   238	    rows.get(id)
   239	        .and_then(|access| access.get(endpoint))
   240	        .copied()
   241	        .unwrap_or(false)
   242	}
   243	
   244	fn abbreviate_home(path: &str, home: Option<&str>) -> String {
   245	    if let Some(home) = home.filter(|home| !home.is_empty()) {
   246	        if path == home {
   247	            return "~".to_owned();
   248	        }
   249	        let prefix = format!("{home}/");
   250	        if let Some(rest) = path.strip_prefix(&prefix) {
   251	            return format!("~/{rest}");
   252	        }
   253	    }
   254	    path.to_owned()
   255	}
   256	
   257	fn created_label(copy: WorkspaceCopy, created_at: i64) -> SharedString {
   258	    let date = chrono::DateTime::from_timestamp_millis(created_at)
   259	        .map(|utc| utc.with_timezone(&chrono::Local));
   260	    let Some(date) = date else {
   261	        return copy.t("hover.created");
   262	    };
   263	    let y = date.format("%Y").to_string();
   264	    let m = date.format("%-m").to_string();
   265	    let d = date.format("%-d").to_string();
   266	    let hh = date.format("%H").to_string();
   267	    let mm = date.format("%M").to_string();
   268	    let ymd = copy
   269	        .t_with("date.ymd", &[("y", &y), ("m", &m), ("d", &d)])
   270	        .to_string();
   271	    let time = format!("{ymd} {hh}:{mm}");
   272	    copy.t_with("hover.created", &[("time", &time)])
   273	}
   274	
   275	impl WorkspaceBrowser {
   276	    fn schedule_workspace_hover(&mut self, key: String, cx: &mut Context<Self>) {
   277	        self.workspace_hover_generation = self.workspace_hover_generation.wrapping_add(1);
   278	        let generation = self.workspace_hover_generation;
   279	        cx.spawn(async move |view, cx| {
   280	            Timer::after(Duration::from_millis(800)).await;
   281	            let _ = view.update(cx, |this, cx| {
   282	                if this.workspace_hover_generation == generation
   283	                    && !matches!(&this.workspace_menu, Some((open, _)) if open == &key)
   284	                {
   285	                    this.workspace_hover = Some(key);
   286	                    cx.notify();
   287	                }
   288	            });
   289	        })
   290	        .detach();
   291	    }
   292	
   293	    fn clear_workspace_hover(&mut self) {
   294	        self.workspace_hover_generation = self.workspace_hover_generation.wrapping_add(1);
   295	        self.workspace_hover = None;
   296	        self.workspace_hover_copied = None;
   297	    }
   298	
   299	    fn copy_workspace_hover_path(&mut self, key: String, path: String, cx: &mut Context<Self>) {
   300	        cx.write_to_clipboard(gpui::ClipboardItem::new_string(path));
   301	        self.workspace_hover_copied = Some(key);
   302	        self.workspace_copy_feedback_generation =
   303	            self.workspace_copy_feedback_generation.wrapping_add(1);
   304	        let generation = self.workspace_copy_feedback_generation;
   305	        cx.spawn(async move |view, cx| {
   306	            Timer::after(Duration::from_millis(1_400)).await;
   307	            let _ = view.update(cx, |this, cx| {
   308	                if this.workspace_copy_feedback_generation == generation {
   309	                    this.workspace_hover_copied = None;
   310	                    cx.notify();
   311	                }
   312	            });
   313	        })
   314	        .detach();
   315	        cx.notify();
   316	    }
   317	
   318	    pub fn new(snapshot: BrowserSnapshot, cx: &mut Context<Self>) -> Self {
   319	        let search_input = cx.new(|cx| {
   320	            let mut input = ComposerInput::new(Draft::new(""), "", cx);
   321	            input.set_can_submit(|_| false);
   322	            input.set_enter_arbitration(|_| true);
   323	            input
   324	        });
   325	        let mut subscriptions = Vec::new();
   326	        subscriptions.push(cx.subscribe(&search_input, |view, input, event, cx| {
   327	            if *event == ComposerInputEvent::DraftChanged {
   328	                let text = input.read(cx).draft().text().replace('\n', "");
   329	                if text != view.chrome.query() {
   330	                    view.chrome.set_query(&text);
   331	                    cx.notify();
   332	                }
   333	            }
   334	        }));
   335	        let locale = cx
   336	            .try_global::<Catalog>()
   337	            .map_or(Locale::En, |catalog| catalog.locale());
   338	        Self {
   339	            copy: workspace_copy(locale),
   340	            snapshot,
   341	            chrome: BrowserChrome::default(),
   342	            watermarks: WatermarkLedger::default(),
   343	            remote: RemoteSearchState::idle(),
   344	            remote_input: String::new(),
   345	            search_generation: 0,
   346	            search_input,
   347	            scroll: ScrollHandle::new(),
   348	            menu_open: false,
   349	            session_menu: None,
   350	            workspace_menu: None,
   351	            workspace_hover: None,
   352	            workspace_hover_generation: 0,
   353	            workspace_hover_copied: None,
   354	            workspace_copy_feedback_generation: 0,
   355	            drag: None,
   356	            pending_drag: None,
   357	            workspace_drag: None,
   358	            pending_workspace_drag: None,
   359	            add_focus: cx.focus_handle().tab_stop(true),
   360	            view_options_focus: cx.focus_handle().tab_stop(true),
   361	            search_button_focus: cx.focus_handle().tab_stop(true),
   362	            clear_focus: cx.focus_handle().tab_stop(true),
   363	            pending_focus_search: false,
   364	            expand_timer_generation: 0,
   365	            _subscriptions: subscriptions,
   366	        }
   367	    }
   368	
   369	    pub fn snapshot(&self) -> &BrowserSnapshot {
   370	        &self.snapshot
   371	    }
   372	    pub fn chrome(&self) -> &BrowserChrome {
   373	        &self.chrome
   374	    }
   375	    pub fn remote(&self) -> &RemoteSearchState {
   376	        &self.remote
   377	    }
   378	
   379	    /// Publish fresh controller/derived snapshots.
   380	    pub fn replace_snapshot(&mut self, snapshot: BrowserSnapshot, cx: &mut Context<Self>) {
   381	        self.snapshot = snapshot;
   382	        cx.notify();
   383	    }
   384	
   385	    /// Host content-search reply for an in-flight query.
   386	    pub fn complete_remote_search(
   387	        &mut self,
   388	        query: &str,
   389	        page: ContentSearchPage,
   390	        cx: &mut Context<Self>,
   391	    ) {
   392	        complete_remote_search(&mut self.remote, query, page);
   393	        cx.notify();
   394	    }
   395	
   396	    /// Host content-search failure for an in-flight query.
   397	    pub fn fail_remote_search(&mut self, query: &str, cx: &mut Context<Self>) {
   398	        fail_remote_search(&mut self.remote, query);
   399	        cx.notify();
   400	    }
   401	
   402	    pub fn focus_search(&self, window: &mut Window, cx: &App) {
   403	        self.search_input.read(cx).focus_handle(cx).focus(window);
   404	    }
   405	
   406	    // ---- projection -------------------------------------------------------
   407	
   408	    fn row_state(&self) -> SessionRowState {
   409	        SessionRowState {
   410	            pinned_session_ids: self.snapshot.pinned_session_ids.clone(),
   411	            archived_session_ids: self.snapshot.archived_session_ids.clone(),
   412	            archived_filter: self.snapshot.archived_filter,
   413	        }
   414	    }
   415	
   416	    fn current_session(&self) -> Option<SessionId> {
   417	        if self.snapshot.panel_active {
   418	            return None;
   419	        }
   420	        self.snapshot.list.main_session_id().cloned()
   421	    }
   422	
   423	    fn current_blank(&self) -> Option<SessionId> {
   424	        let main = self.snapshot.list.main_session_id()?;
   425	        self.snapshot
   426	            .list
   427	            .by_id
   428	            .get(main)
   429	            .filter(|summary| summary.blank)
   430	            .map(|summary| summary.id.clone())
   431	    }
   432	
   433	    fn ordering_inputs(&self) -> OrderingInputs<'_> {
   434	        OrderingInputs {
   435	            list: &self.snapshot.list,
   436	            order_by: self.snapshot.order_by,
   437	            session_order_by_account: &self.snapshot.session_order_by_account,
   438	            row_state: self.row_state(),
   439	            current_blank: self.current_blank(),
   440	        }
   441	    }
   442	
   443	    /// Workspaces with browser-projected session order applied.
   444	    fn ordered_workspaces(&self) -> Vec<WorkspaceView> {
   445	        let inputs = self.ordering_inputs();
   446	        self.snapshot
   447	            .workspaces
   448	            .iter()
   449	            .map(|workspace| {
   450	                let mut ordered = workspace.clone();
   451	                ordered.session_ids = ordered_workspace_sessions(workspace, &inputs);
   452	                ordered
   453	            })
   454	            .collect()
   455	    }
   456	
   457	    fn ordered_ungrouped(&self) -> Vec<SessionId> {
   458	        let inputs = self.ordering_inputs();
   459	        let members = ungrouped_member_ids(&self.snapshot.list, &self.snapshot.workspaces);
   460	        ordered_ungrouped_sessions(&members, &inputs)
   461	    }
   462	
   463	    fn ordered_flat(&self) -> Vec<SessionId> {
   464	        ordered_flat_sessions(&self.ordering_inputs())
   465	    }
   466	
   467	    fn active_orders(&self) -> HashMap<String, Vec<SessionId>> {
   468	        active_session_orders(
   469	            &self.ordered_workspaces(),
   470	            &self.ordered_ungrouped(),
   471	            &self.ordered_flat(),
   472	        )
   473	    }
   474	
   475	    /// Derive the tree projection exactly as the component body does.
   476	    fn derive_tree(&self) -> TreeProjection {
   477	        let workspaces = self.ordered_workspaces();
   478	        let nest = self.snapshot.group_by == SessionGroupBy::WorkspaceTree;
   479	        let parents = workspace_parents(&workspaces, nest);
   480	        let expanded = expanded_groups(&workspaces, &self.snapshot.group_expansion, &parents);
   481	        let ungrouped = self.ordered_ungrouped();
   482	        let groups = derive_groups(
   483	            &self.snapshot.list,
   484	            &workspaces,
   485	            &self.row_state(),
   486	            &self.snapshot.statuses,
   487	            &TreeView {
   488	                expanded_groups: expanded,
   489	                ungrouped_order: Some(ungrouped.clone()),
   490	            },
   491	        );
   492	        let children = children_by_parent(&groups, &parents);
   493	        let roots = children.get(&None).cloned().unwrap_or_default();
   494	        TreeProjection {
   495	            workspaces,
   496	            parents,
   497	            groups,
   498	            children,
   499	            roots,
   500	            ungrouped,
   501	        }
   502	    }
   503	
   504	    fn group_map(groups: &[GroupNode]) -> HashMap<&str, &GroupNode> {
   505	        groups
   506	            .iter()
   507	            .map(|group| (group.key.as_str(), group))
   508	            .collect()
   509	    }
   510	
   511	    // ---- watermark raising -------------------------------------------------
   512	
   513	    /// Raise watermarks monotonically for attention-bearing rows and the
   514	    /// reveal target. Mirroring the during-render raise, this converges in one
   515	    /// pass because raising never lowers a mark.
   516	    fn sync_watermarks(&mut self) {
   517	        let tree = self.derive_tree();
   518	        let active_groups: HashSet<&str> =
   519	            tree.groups.iter().map(|group| group.key.as_str()).collect();
   520	        self.watermarks
   521	            .drop_matching(|key| !active_groups.contains(key));
   522	        if self.snapshot.group_by == SessionGroupBy::Flat {
   523	            return;
   524	        }
   525	        let current = self.current_session();
   526	        let reveal = self.chrome.reveal_session_id().cloned();
   527	        let reveal_group = compute_reveal_group(
   528	            &tree.workspaces,
   529	            reveal.as_ref(),
   530	            self.snapshot.workspace_ready,
   531	        );
   532	        let folded: HashSet<&str> = tree
   533	            .groups
   534	            .iter()
   535	            .filter(|group| !group.expanded)
   536	            .map(|group| group.key.as_str())
   537	            .collect();
   538	        let mut required: HashMap<String, u32> = HashMap::new();
   539	        for group in &tree.groups {
   540	            if under_folded_ancestor(&group.key, &folded, &tree.parents) {
   541	                continue;
   542	            }
   543	            let baseline = SESSION_WATERMARK_BASE.max(required_watermark(
   544	                &group.sessions,
   545	                current.as_ref(),
   546	                if group.key == reveal_group.as_deref().unwrap_or("\u{1}never") {
   547	                    reveal.as_ref()
   548	                } else {
   549	                    None
   550	                },
   551	            ));
   552	            required.insert(group.key.clone(), baseline);
   553	        }
   554	        self.watermarks.raise_required(&required);
   555	    }
   556	
   557	    // ---- remote search debounce --------------------------------------------
   558	
   559	    /// The debounce effect: an empty query resets immediately; a non-empty
   560	    /// query commits Loading synchronously and schedules the Host request after
   561	    /// [`SEARCH_DEBOUNCE_MS`].
   562	    fn sync_remote_search(&mut self, cx: &mut Context<Self>) {
   563	        let normalized = self.chrome.normalized_query();
   564	        if normalized == self.remote_input {
   565	            return;
   566	        }
   567	        self.remote_input = normalized.clone();
   568	        self.search_generation = self.search_generation.wrapping_add(1);
   569	        if normalized.is_empty() {
   570	            self.remote = RemoteSearchState::idle();
   571	            return;
   572	        }
   573	        self.remote = RemoteSearchState::loading(normalized.clone());
   574	        let generation = self.search_generation;
   575	        cx.spawn(async move |view, cx| {
   576	            Timer::after(Duration::from_millis(SEARCH_DEBOUNCE_MS)).await;
   577	            let _ = view.update(cx, |this, cx| {
   578	                if this.search_generation == generation {
   579	                    cx.emit(WorkspaceBrowserEvent::RemoteSearchRequested(normalized));
   580	                }
   581	            });
   582	        })
   583	        .detach();
   584	    }
   585	
   586	    // ---- drag commits -------------------------------------------------------
   587	
   588	    fn commit_session_drag(&mut self, active: DragState, over: DragOver, cx: &mut Context<Self>) {
   589	        self.drag = None;
   590	        let tree = self.derive_tree();
   591	        let Some(group) = tree.groups.iter().find(|g| g.key == active.account_key) else {
   592	            cx.notify();
   593	            return;
   594	        };
   595	        if over.id == active.session_id {
   596	            cx.notify();
   597	            return;
   598	        }
   599	        let account_session_ids = if active.account_key == UNGROUPED_KEY {
   600	            tree.ungrouped.clone()
   601	        } else {
   602	            match tree
   603	                .workspaces
   604	                .iter()
   605	                .find(|workspace| workspace.workspace_id == active.account_key)
   606	            {
   607	                Some(workspace) => workspace.session_ids.clone(),
   608	                None => {
   609	                    cx.notify();
   610	                    return;
   611	                }
   612	            }
   613	        };
   614	        let watermark = self.watermarks.watermark_for(&group.key);
   615	        let rendered = watermark_rows(&group.sessions, watermark).rows;
   616	        if let Some(next_order) =
   617	            session_drag_order(&account_session_ids, &rendered, &active, &over)
   618	        {
   619	            cx.emit(WorkspaceBrowserEvent::SetSessionOrder {
   620	                account_key: active.account_key.clone(),
   621	                order: next_order,
   622	            });
   623	        }
   624	        cx.notify();
   625	    }
   626	
   627	    fn commit_workspace_drag(
   628	        &mut self,
   629	        active: WorkspaceDragState,
   630	        over: WorkspaceDragOver,
   631	        cx: &mut Context<Self>,
   632	    ) {
   633	        self.workspace_drag = None;
   634	        let tree = self.derive_tree();
   635	        let owner = tree.parents.get(&active.workspace_id).cloned().flatten();
   636	        let siblings: Vec<WorkspaceId> = tree
   637	            .workspaces
   638	            .iter()
   639	            .filter(|workspace| {
   640	                tree.parents.get(&workspace.workspace_id).cloned().flatten() == owner
   641	            })
   642	            .map(|workspace| workspace.workspace_id.clone())
   643	            .collect();
   644	        if let crate::units::u165c::drag::WorkspaceDropResolution::InsertBefore { anchor } =
   645	            resolve_workspace_drop(&siblings, &active, &over)
   646	        {
   647	            cx.emit(WorkspaceBrowserEvent::InsertWorkspaceBefore {
   648	                workspace_id: active.workspace_id.clone(),
   649	                anchor,
   650	            });
   651	        }
   652	        cx.notify();
   653	    }
   654	
   655	    // ---- search gestures ----------------------------------------------------
   656	
   657	    fn apply_chrome_effects(
   658	        &mut self,
   659	        effects: crate::units::u165c::browser_state::ChromeEffects,
   660	        window: &mut Window,
   661	        cx: &mut Context<Self>,
   662	    ) {
   663	        if effects.close_add_workspace {
   664	            cx.emit(WorkspaceBrowserEvent::CloseAddWorkspace);
   665	        }
   666	        if effects.expand_sidebar {
   667	            cx.emit(WorkspaceBrowserEvent::ExpandSidebar);
   668	        }
   669	        if effects.blur_search {
   670	            window.blur();
   671	        }
   672	        if effects.focus_search {
   673	            let input = self.search_input.clone();
   674	            let focus = input.read(cx).focus_handle(cx);
   675	            window.defer(cx, move |window, _| focus.focus(window));
   676	        }
   677	    }
   678	
   679	    fn clear_search_text(&mut self, cx: &mut Context<Self>) {
   680	        self.search_input.update(cx, |input, cx| {
   681	            input.set_draft(Draft::new(""), cx);
   682	        });
   683	    }
   684	
   685	    fn dismiss_search(&mut self, cx: &mut Context<Self>) {
   686	        self.chrome.dismiss_search(self.snapshot.wide);
   687	        self.clear_search_text(cx);
   688	        cx.notify();
   689	    }
   690	
   691	    fn open_search_result(&mut self, session_id: &SessionId, cx: &mut Context<Self>) {
   692	        if self.snapshot.archived_session_ids.contains(session_id) {
   693	            cx.emit(WorkspaceBrowserEvent::NotifyArchivedNotOpenable);
   694	            return;
   695	        }
   696	        self.chrome
   697	            .open_search_result(session_id, self.snapshot.wide);
   698	        self.clear_search_text(cx);
   699	        cx.emit(WorkspaceBrowserEvent::OpenSession(session_id.clone()));
   700	        cx.notify();
   701	    }
   702	
   703	    fn guarded_open(&self, session_id: &SessionId, cx: &mut Context<Self>) {
   704	        if self.snapshot.archived_session_ids.contains(session_id) {
   705	            cx.emit(WorkspaceBrowserEvent::NotifyArchivedNotOpenable);
   706	        } else {
   707	            cx.emit(WorkspaceBrowserEvent::OpenSession(session_id.clone()));
   708	        }
   709	    }
   710	
   711	    // ---- rendering ----------------------------------------------------------
   712	
   713	    fn tooltip_text(text: SharedString) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
   714	        move |_, cx| cx.new(|_| BrowserTooltip(text.clone())).into()
   715	    }
   716	
   717	    fn header_icon_button(
   718	        id: &'static str,
   719	        glyph: &'static str,
   720	        glyph_size: f32,
   721	        label: SharedString,
   722	        focus: &FocusHandle,
   723	        rail: bool,
   724	        cx: &mut Context<Self>,
   725	    ) -> gpui::Stateful<Div> {
   726	        let size = if rail { 36.0 } else { 28.0 };
   727	        let p = cx.theme().palette;
   728	        let hover = p.alias_interactive_bg_hover;
   729	        div()
   730	            .id(id)
   731	            .flex()
   732	            .flex_none()
   733	            .items_center()
   734	            .justify_center()
   735	            .size(px(size))
   736	            .rounded(px(if rail { radius::MD } else { radius::SM }))
   737	            .cursor_pointer()
   738	            .text_color(if rail {
   739	                p.alias_label_primary
   740	            } else {
   741	                p.alias_label_secondary
   742	            })
   743	            .hover(move |s| s.bg(hover))
   744	            .track_focus(focus)
   745	            .focus_ring_inset(cx)
   746	            .tooltip(Self::tooltip_text(label))
   747	            .child(icon(glyph).size(glyph_size))
   748	    }
   749	
   750	    fn render_section_header(&mut self, cx: &mut Context<Self>) -> AnyElement {
   751	        let p = cx.theme().palette;
   752	        let copy = self.copy;
   753	        let wide = self.snapshot.wide;
   754	        let expanded = self.chrome.search_expanded();
   755	        let rail = !wide;
   756	        let spacing_motion = wide && self.chrome.spacing_motion();
   757	        let mut header = div()
   758	            .flex()
   759	            .flex_none()
   760	            .items_center()
   761	            .justify_end()
   762	            .gap(px(if rail { 0.0 } else { 4.0 }))
   763	            .h(px(36.0))
   764	            .pl(px(if rail { 0.0 } else { sidebar::ROW_PADDING }))
   765	            .mb(px(if rail { 12.0 } else { 0.0 }))
   766	            .rounded(px(radius::MD))
   767	            .overflow_hidden()
   768	            .text_color(p.alias_label_tertiary);
   769	        if wide && !expanded {
   770	            // `.sectionHeader:not(:has(.searchExpanded))` — 1px right padding.
   771	            header = header.pr(px(1.0));
   772	        }
   773	        let _ = spacing_motion;
   774	        if wide {
   775	            // Section label: collapses away as the search expands.
   776	            let label_text = if self.snapshot.group_by == SessionGroupBy::Flat {
   777	                copy.t("section.sessions")
   778	            } else {
   779	                copy.t("section.workspaces")
   780	            };
   781	            header = header.child(
   782	                div()
   783	                    .flex_none()
   784	                    .max_w(if expanded { px(0.0) } else { px(f32::MAX) })
   785	                    .min_w_0()
   786	                    .overflow_hidden()
   787	                    .whitespace_nowrap()
   788	                    .line_height(px(20.0))
   789	                    .when(expanded, |label| label.mr(px(-4.0)))
   790	                    .when(!expanded, |label| label.child(label_text)),
   791	            );
   792	            header = header.child(self.render_search_slot(cx));
   793	        }
   794	        // Trailing actions: hidden while the search is expanded (wide only).
   795	        let hidden = wide && expanded;
   796	        let view_options = Self::header_icon_button(
   797	            "view-options",
   798	            "sliders-two-outline",
   799	            16.0,
   800	            copy.t("viewOptions.label"),
   801	            &self.view_options_focus.clone(),
   802	            rail,
   803	            cx,
   804	        )
   805	        .on_click(cx.listener(|this, _, _, cx| {
   806	            this.menu_open = !this.menu_open;
   807	            cx.notify();
   808	        }));
   809	        let mut actions = div()
   810	            .flex()
   811	            .flex_none()
   812	            .items_center()
   813	            .gap(px(4.0))
   814	            .overflow_hidden()
   815	            .max_w(if hidden { px(0.0) } else { px(60.0) });
   816	        if wide {
   817	            actions = actions.child(view_options);
   818	        }
   819	        if self.snapshot.directory_flow_available {
   820	            let add = Self::header_icon_button(
   821	                "workspace-add",
   822	                "project-add-outline",
   823	                if wide { 16.0 } else { 18.0 },
   824	                copy.t("workspace.add"),
   825	                &self.add_focus.clone(),
   826	                rail,
   827	                cx,
   828	            )
   829	            .on_click(cx.listener(|_, _, _, cx| {
   830	                cx.emit(WorkspaceBrowserEvent::RequestAddWorkspace);
   831	            }));
   832	            actions = actions.child(add);
   833	        }
   834	        header = header.child(actions);
   835	        header.into_any_element()
   836	    }
   837	
   838	    fn render_search_slot(&mut self, cx: &mut Context<Self>) -> AnyElement {
   839	        let p = cx.theme().palette;
   840	        let copy = self.copy;
   841	        let expanded = self.chrome.search_expanded();
   842	        let input = self.search_input.clone();
   843	        // The search pill: collapsed it is a 28px icon button; expanded it grows
   844	        // to fill the room between title and actions with a border.
   845	        let search_button = Self::header_icon_button(
   846	            "search-button",
   847	            "search-outline",
   848	            if expanded { 11.0 } else { 14.0 },
   849	            copy.t("search"),
   850	            &self.search_button_focus.clone(),
   851	            false,
   852	            cx,
   853	        )
   854	        .on_click(cx.listener(|_, _, _, cx| {
   855	            cx.emit(WorkspaceBrowserEvent::RequestSearch);
   856	        }));
   857	        let mut pill = div()
   858	            .id("search-pill")
   859	            .flex()
   860	            .flex_none()
   861	            .items_center()
   862	            .w_full()
   863	            .h(px(if expanded { 32.0 } else { 28.0 }))
   864	            .rounded(px(if expanded { radius::MD } else { radius::SM }))
   865	            .cursor_text()
   866	            .overflow_hidden()
   867	            .text_color(if expanded {
   868	                p.alias_label_tertiary
   869	            } else {
   870	                p.alias_label_secondary
   871	            })
   872	            .when(expanded, |pill| {
   873	                pill.border(px(0.5))
   874	                    .border_color(p.alias_border_l4)
   875	                    .pr(px(4.0))
   876	            })
   877	            .on_click(cx.listener(|this, _, window, cx| {
   878	                let effects = this.chrome.activate_search(this.snapshot.wide);
   879	                this.apply_chrome_effects(effects, window, cx);
   880	                cx.notify();
   881	            }))
   882	            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
   883	                // Escape inside the input: empty the query and collapse.
   884	                if event.keystroke.key == "escape" && !event.is_held {
   885	                    this.dismiss_search(cx);
   886	                    cx.stop_propagation();
   887	                }
   888	            }))
   889	            .child(search_button);
   890	        // The input is invisible (but mounted) while collapsed.
   891	        if expanded {
   892	            pill = pill.child(div().flex_1().min_w_0().ml(px(-2.0)).child(input));
   893	            let clear = div()
   894	                .id("search-clear")
   895	                .flex()
   896	                .flex_none()
   897	                .items_center()
   898	                .justify_center()
   899	                .size(px(24.0))
   900	                .rounded(px(radius::SM))
   901	                .cursor_pointer()
   902	                .text_color(p.alias_label_secondary)
   903	                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
   904	                .track_focus(&self.clear_focus)
   905	                .focus_ring_inset(cx)
   906	                .tooltip(Self::tooltip_text(copy.t("search.clear")))
   907	                .on_click(cx.listener(|this, _, _, cx| {
   908	                    this.dismiss_search(cx);
   909	                    cx.stop_propagation();
   910	                }))
   911	                .child(icon("close-fill").size(14.0));
   912	            pill = pill.child(clear);
   913	        }
   914	        div()
   915	            .flex_1()
   916	            .min_w_0()
   917	            .max_w(if expanded { px(f32::MAX) } else { px(28.0) })
   918	            .flex()
   919	            .items_center()
   920	            .child(pill)
   921	            .into_any_element()
   922	    }
   923	
   924	    /// The collapsed rail keeps search as its own 36px control.
   925	    fn render_rail_search(&mut self, cx: &mut Context<Self>) -> AnyElement {
   926	        let copy = self.copy;
   927	        let p = cx.theme().palette;
   928	        let button = Self::header_icon_button(
   929	            "rail-search",
   930	            "search-outline",
   931	            18.0,
   932	            copy.t("search"),
   933	            &self.search_button_focus.clone(),
   934	            true,
   935	            cx,
   936	        )
   937	        .on_click(cx.listener(|_, _, _, cx| {
   938	            cx.emit(WorkspaceBrowserEvent::RequestSearch);
   939	        }));
   940	        let _ = p;
   941	        div()
   942	            .flex()
   943	            .items_center()
   944	            .size(px(36.0))
   945	            .mb(px(12.0))
   946	            .rounded(px(radius::MD))
   947	            .child(button)
   948	            .into_any_element()
   949	    }
   950	
   951	    fn render_view_options_menu(&mut self, cx: &mut Context<Self>) -> AnyElement {
   952	        let p = cx.theme().palette;
   953	        let copy = self.copy;
   954	        let selected: HashSet<&'static str> = [
   955	            group_by_menu_id(self.snapshot.group_by),
   956	            order_by_menu_id(self.snapshot.order_by),
   957	            archived_filter_menu_id(self.snapshot.archived_filter),
   958	        ]
   959	        .into_iter()
   960	        .collect();
   961	        let mut list = div()
   962	            .id("view-options-menu")
   963	            .flex()
   964	            .flex_col()
   965	            .min_w(px(200.0))
   966	            .py(px(4.0))
   967	            .rounded(px(radius::MD))
   968	            .bg(p.alias_bg_layer_2)
   969	            .border(px(0.5))
   970	            .border_color(p.alias_border_l3)
   971	            .shadow(cx.theme().elevation_soft(p.alias_border_l2));
   972	        for row in view_menu_rows() {
   973	            match row {
   974	                ViewMenuRow::Separator => {
   975	                    list = list.child(
   976	                        div()
   977	                            .h(px(1.0))
   978	                            .mx(px(8.0))
   979	                            .my(px(4.0))
   980	                            .bg(p.alias_border_l3),
   981	                    );
   982	                }
   983	                ViewMenuRow::Label(_) => {
   984	                    let key = view_menu_label_key(row).unwrap_or("");
   985	                    list = list.child(
   986	                        div()
   987	                            .px(px(12.0))
   988	                            .pt(px(6.0))
   989	                            .pb(px(2.0))
   990	                            .text_size(px(11.0))
   991	                            .line_height(px(16.0))
   992	                            .text_color(p.alias_label_caption)
   993	                            .child(copy.t(key)),
   994	                    );
   995	                }
   996	                ViewMenuRow::Item(id) => {
   997	                    let key = view_menu_label_key(row).unwrap_or("");
   998	                    let glyph = view_menu_icon(row);
   999	                    let is_selected = selected.contains(id);
  1000	                    let id_owned = (*id).to_owned();
  1001	                    let hover = p.alias_interactive_bg_hover;
  1002	                    list = list.child(
  1003	                        div()
  1004	                            .id(SharedString::from(format!("menu-{id}")))
  1005	                            .flex()
  1006	                            .items_center()
  1007	                            .gap(px(8.0))
  1008	                            .h(px(28.0))
  1009	                            .px(px(12.0))
  1010	                            .cursor_pointer()
  1011	                            .text_size(px(13.0))
  1012	                            .line_height(px(18.0))
  1013	                            .text_color(p.alias_label_primary)
  1014	                            .hover(move |s| s.bg(hover))
  1015	                            .on_click(cx.listener(move |this, _, _, cx| {
  1016	                                this.menu_open = false;
  1017	                                match interpret_menu_selection(&id_owned) {
  1018	                                    Some(ViewMenuPick::Group(mode)) => {
  1019	                                        cx.emit(WorkspaceBrowserEvent::SetGroupBy(mode));
  1020	                                    }
  1021	                                    Some(ViewMenuPick::Order(mode)) => {
  1022	                                        cx.emit(WorkspaceBrowserEvent::SetOrderBy(mode));
  1023	                                    }
  1024	                                    Some(ViewMenuPick::ArchivedFilter(filter)) => {
  1025	                                        cx.emit(WorkspaceBrowserEvent::SetArchivedFilter(filter));
  1026	                                    }
  1027	                                    None => {}
  1028	                                }
  1029	                                cx.notify();
  1030	                            }))
  1031	                            .child(div().flex_none().w(px(16.0)).children(glyph.map(|glyph| {
  1032	                                icon(glyph).size(14.0).color(p.alias_label_secondary)
  1033	                            })))
  1034	                            .child(div().flex_1().min_w_0().child(copy.t(key)))
  1035	                            .children(is_selected.then(|| {
  1036	                                icon("check-outline")
  1037	                                    .size(14.0)
  1038	                                    .color(p.alias_label_secondary)
  1039	                            })),
  1040	                    );
  1041	                }
  1042	            }
  1043	        }
  1044	        // Anchored at the trailing end of the header, overlaying the list
  1045	        // (the web version uses a portal because the header clips overflow).
  1046	        // The full-region backdrop closes the menu on any outside click while
  1047	        // staying below the menu card itself in paint order.
  1048	        div()
  1049	            .absolute()
  1050	            .inset_0()
  1051	            .child(
  1052	                div()
  1053	                    .id("view-options-backdrop")
  1054	                    .absolute()
  1055	                    .inset_0()
  1056	                    .on_click(cx.listener(|this, _, _, cx| {
  1057	                        this.menu_open = false;
  1058	                        cx.notify();
  1059	                    })),
  1060	            )
  1061	            .child(div().absolute().top(px(36.0)).right(px(0.0)).child(list))
  1062	            .into_any_element()
  1063	    }
  1064	
  1065	    // ---- session rows -------------------------------------------------------
  1066	
  1067	    #[allow(clippy::too_many_arguments)]
  1068	    fn render_session_row(
  1069	        &mut self,
  1070	        node: &SessionNode,
  1071	        depth: usize,
  1072	        current: Option<&SessionId>,
  1073	        reveal: Option<&SessionId>,
  1074	        group_key: &str,
  1075	        cx: &mut Context<Self>,
  1076	    ) -> AnyElement {
  1077	        let p = cx.theme().palette;
  1078	        let copy = self.copy;
  1079	        let selected = current == Some(&node.id);
  1080	        let id = node.id.clone();
  1081	        let title = if node.title.is_empty() {
  1082	            if node.blank {
  1083	                copy.t("session.new")
  1084	            } else {
  1085	                copy.t("session.untitled")
  1086	            }
  1087	        } else {
  1088	            SharedString::from(node.title.clone())
  1089	        };
  1090	        let row_id = SharedString::from(format!("session:{}", node.id));
  1091	        let mut row = div()
  1092	            .id(row_id)
  1093	            .flex()
  1094	            .flex_none()
  1095	            .relative()
  1096	            .w_full()
  1097	            .h(px(ROW_HEIGHT))
  1098	            .items_center()
  1099	            .min_w_0()
  1100	            .mt(px(ROW_GAP))
  1101	            .rounded(px(radius::SM))
  1102	            .cursor_pointer()
  1103	            .pl(px(
  1104	                sidebar::ROW_PADDING - view_ring_inset() + TREE_INDENT * depth as f32
  1105	            ))
  1106	            .pr(px(9.0))
  1107	            .gap(px(sidebar::LABEL_GAP))
  1108	            .text_size(px(sidebar::FONT_SIZE))
  1109	            .line_height(px(20.0))
  1110	            .text_color(if node.archived {
  1111	                p.alias_label_caption
  1112	            } else {
  1113	                p.alias_label_primary
  1114	            })
  1115	            .hover(move |s| s.bg(p.alias_interactive_bg_hover));
  1116	        if selected {
  1117	            row = row.bg(p.alias_interactive_bg_hover);
  1118	        }
  1119	        // Leading slot: activity marker.
  1120	        let activity = activity_of(node);
  1121	        row = row.child(
  1122	            div()
  1123	                .flex()
  1124	                .flex_none()
  1125	                .w(px(16.0))
  1126	                .h(px(20.0))
  1127	                .items_center()
  1128	                .justify_center()
  1129	                .children(
  1130	                    (!node.blank && !node.archived)
  1131	                        .then(|| activity_marker(activity, cx))
  1132	                        .flatten(),
  1133	                ),
  1134	        );
  1135	        row = row.child(
  1136	            dsh_ui_prelude::components::truncated(title)
  1137	                .flex_1()
  1138	                .mr(px(6.0)),
  1139	        );
  1140	        if !node.blank {
  1141	            let action_id = node.id.clone();
  1142	            let archived = node.archived;
  1143	            row = row.child(
  1144	                div()
  1145	                    .id(SharedString::from(format!("archive:{}", node.id)))
  1146	                    .flex()
  1147	                    .flex_none()
  1148	                    .items_center()
  1149	                    .justify_center()
  1150	                    .size(px(20.0))
  1151	                    .rounded(px(radius::XS))
  1152	                    .cursor_pointer()
  1153	                    .text_color(p.alias_label_tertiary)
  1154	                    .hover(move |s| s.text_color(p.alias_label_primary))
  1155	                    .on_click(cx.listener(move |_, _, _, cx| {
  1156	                        cx.stop_propagation();
  1157	                        if archived {
  1158	                            cx.emit(WorkspaceBrowserEvent::UnarchiveSession(action_id.clone()));
  1159	                        } else {
  1160	                            cx.emit(WorkspaceBrowserEvent::ArchiveSession(action_id.clone()));
  1161	                        }
  1162	                    }))
  1163	                    .child(
  1164	                        icon(if node.archived {
  1165	                            "unarchive-outline"
  1166	                        } else {
  1167	                            "archive-outline"
  1168	                        })
  1169	                        .size(14.0),
  1170	                    ),
  1171	            );
  1172	        }
  1173	        if !node.blank && !node.archived {
  1174	            let pin_id = node.id.clone();
  1175	            let pinned = node.pinned;
  1176	            row = row.child(
  1177	                div()
  1178	                    .id(SharedString::from(format!("pin:{}", node.id)))
  1179	                    .flex()
  1180	                    .flex_none()
  1181	                    .items_center()
  1182	                    .justify_center()
  1183	                    .size(px(20.0))
  1184	                    .rounded(px(radius::XS))
  1185	                    .cursor_pointer()
  1186	                    .text_color(if pinned {
  1187	                        p.alias_label_primary_bluish
  1188	                    } else {
  1189	                        p.alias_label_tertiary
  1190	                    })
  1191	                    .hover(move |s| s.text_color(p.alias_label_primary))
  1192	                    .on_click(cx.listener(move |_, _, _, cx| {
  1193	                        cx.stop_propagation();
  1194	                        if pinned {
  1195	                            cx.emit(WorkspaceBrowserEvent::UnpinSession(pin_id.clone()));
  1196	                        } else {
  1197	                            cx.emit(WorkspaceBrowserEvent::PinSession(pin_id.clone()));
  1198	                        }
  1199	                    }))
  1200	                    .child(icon(if pinned { "pin-fill" } else { "pin-outline" }).size(14.0)),
  1201	            );
  1202	        }
  1203	        if !node.blank && node.pinned && !node.archived {
  1204	            row = row.child(
  1205	                div()
  1206	                    .flex()
  1207	                    .flex_none()
  1208	                    .w(px(16.0))
  1209	                    .h(px(20.0))
  1210	                    .items_center()
  1211	                    .justify_center()
  1212	                    .child(icon("pin-fill").size(14.0).color(p.alias_label_caption)),
  1213	            );
  1214	        }
  1215	        // Activation: open, with the archived guard. Double-click renames.
  1216	        row = row.on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
  1217	            if event.is_keyboard() {
  1218	                return;
  1219	            }
  1220	            let double =
  1221	                matches!(event, gpui::ClickEvent::Mouse(mouse) if mouse.down.click_count >= 2);
  1222	            if double
  1223	                && !id.is_empty()
  1224	                && access_allowed(&this.snapshot.session_access, &id, "session/rename")
  1225	            {
  1226	                let current_title = this
  1227	                    .snapshot
  1228	                    .list
  1229	                    .by_id
  1230	                    .get(&id)
  1231	                    .and_then(|summary: &SessionSummary| summary.title.clone())
  1232	                    .unwrap_or_default();
  1233	                cx.emit(WorkspaceBrowserEvent::RenameSessionRequest {
  1234	                    session_id: id.clone(),
  1235	                    current_title,
  1236	                });
  1237	                return;
  1238	            }
  1239	            this.guarded_open(&id, cx);
  1240	        }));
  1241	        // Reveal: scroll into view once when this row is the reveal target.
  1242	        if reveal == Some(&node.id) {
  1243	            let reveal_id = node.id.clone();
  1244	            row = row.on_mouse_move(cx.listener(move |this, _, _, _cx| {
  1245	                // Painted rows of the reveal target acknowledge once; the cheap
  1246	                // mouse-move hook doubles as the post-mount signal because a
  1247	                // revealed row is always painted under the pointer flow.
  1248	                this.chrome.acknowledge_reveal(&reveal_id);
  1249	            }));
  1250	        }
  1251	        // Context menu: secondary click opens the structured Session menu
  1252	        // for this row; entries dispatch as plain intents.
  1253	        if !node.blank {
  1254	            let menu_target = node.id.clone();
  1255	            row = row.on_mouse_down(
  1256	                MouseButton::Right,
  1257	                cx.listener(move |this, _, _, cx| {
  1258	                    this.session_menu = Some(menu_target.clone());
  1259	                    cx.stop_propagation();
  1260	                    cx.notify();
  1261	                }),
  1262	            );
  1263	            if self.session_menu.as_deref() == Some(node.id.as_str()) {
  1264	                row = row.child(self.render_session_menu(node, cx));
  1265	            }
  1266	        }
  1267	        // Drag start: press on the row body, moved past the threshold.
  1268	        let drag_account = group_key.to_owned();
  1269	        let drag_id = node.id.clone();
  1270	        let drag_pinned = node.pinned;
  1271	        if !node.blank {
  1272	            row = row.on_mouse_down(
  1273	                MouseButton::Left,
  1274	                cx.listener(move |this, event: &gpui::MouseDownEvent, _, _cx| {
  1275	                    if event.click_count > 1 {
  1276	                        return;
  1277	                    }
  1278	                    this.pending_drag = Some(PendingDrag {
  1279	                        account_key: drag_account.clone(),
  1280	                        session_id: drag_id.clone(),
  1281	                        pinned: drag_pinned,
  1282	                        origin_y: f32::from(event.position.y),
  1283	                    });
  1284	                }),
  1285	            );
  1286	        }
  1287	        // Insertion marker halves while a compatible session drag is active.
  1288	        if let Some(active) = self.drag.clone() {
  1289	            let compatible = active.account_key == group_key && active.pinned == node.pinned;
  1290	            if compatible {
  1291	                let marker = active
  1292	                    .over
  1293	                    .as_ref()
  1294	                    .filter(|over| over.id == node.id)
  1295	                    .map(|over| over.half);
  1296	                row = row.children(self.drop_zones(
  1297	                    marker,
  1298	                    DropZoneTarget::Session {
  1299	                        node_id: node.id.clone(),
  1300	                        blank: node.blank,
  1301	                    },
  1302	                    cx,
  1303	                ));
  1304	            }
  1305	        }
  1306	        row.into_any_element()
  1307	    }
  1308	
  1309	    /// Two half-height hover zones computing the insertion half without any
  1310	    /// bounds measurement, plus the marker line for the active half.
  1311	    fn drop_zones(
  1312	        &self,
  1313	        marker: Option<DropHalf>,
  1314	        target: DropZoneTarget,
  1315	        cx: &mut Context<Self>,
  1316	    ) -> Vec<AnyElement> {
  1317	        let p = cx.theme().palette;
  1318	        let mut zones = Vec::new();
  1319	        for half in [DropHalf::Before, DropHalf::After] {
  1320	            let target_clone = target.clone();
  1321	            let mut zone = div()
  1322	                .id(SharedString::from(format!(
  1323	                    "zone-{}-{}",
  1324	                    target.id(),
  1325	                    if half == DropHalf::Before {
  1326	                        "top"
  1327	                    } else {
  1328	                        "bottom"
  1329	                    }
  1330	                )))
  1331	                .absolute()
  1332	                .left_0()
  1333	                .right_0()
  1334	                .h(relative(0.5));
  1335	            zone = if half == DropHalf::Before {
  1336	                zone.top_0()
  1337	            } else {
  1338	                zone.bottom_0()
  1339	            };
  1340	            zone = zone.on_mouse_move(cx.listener(move |this, _, _, cx| {
  1341	                this.hover_drop_zone(&target_clone, half);
  1342	                cx.notify();
  1343	            }));
  1344	            if marker == Some(half) {
  1345	                // The 12px insertion strip: chevron pair + 2px rule in the
  1346	                // business-primary color. GPUI has no multi-gradient paint, so
  1347	                // the rule carries the marker on its own.
  1348	                let bar_top = half == DropHalf::Before;
  1349	                zones.push(
  1350	                    div()
  1351	                        .absolute()
  1352	                        .left_0()
  1353	                        .right_0()
  1354	                        .h(px(2.0))
  1355	                        .when(bar_top, |bar| bar.top(px(-1.0)))
  1356	                        .when(!bar_top, |bar| bar.bottom(px(-1.0)))
  1357	                        .bg(p.alias_state_business_primary)
  1358	                        .into_any_element(),
  1359	                );
  1360	            }
  1361	            zones.push(zone.into_any_element());
  1362	        }
  1363	        zones
  1364	    }
  1365	
  1366	    fn hover_drop_zone(&mut self, target: &DropZoneTarget, half: DropHalf) {
  1367	        match target {
  1368	            DropZoneTarget::Session { node_id, blank } => {
  1369	                let half = normalize_half(*blank, half);
  1370	                if let Some(active) = &mut self.drag {
  1371	                    active.over = Some(DragOver {
  1372	                        id: node_id.clone(),
  1373	                        half,
  1374	                    });
  1375	                }
  1376	            }
  1377	            DropZoneTarget::Workspace { workspace_id } => {
  1378	                if let Some(active) = &mut self.workspace_drag {
  1379	                    active.over = Some(WorkspaceDragOver {
  1380	                        id: workspace_id.clone(),
  1381	                        half,
  1382	                    });
  1383	                }
  1384	            }
  1385	        }
  1386	    }
  1387	
  1388	    // ---- groups --------------------------------------------------------------
  1389	
  1390	    #[allow(clippy::too_many_arguments)]
  1391	    fn render_group(
  1392	        &mut self,
  1393	        key: &str,
  1394	        depth: usize,
  1395	        tree: &TreeProjection,
  1396	        current: Option<&SessionId>,
  1397	        current_ancestors: &HashSet<String>,
  1398	        reveal: Option<&SessionId>,
  1399	        reveal_group: Option<&str>,
  1400	        cx: &mut Context<Self>,
  1401	    ) -> AnyElement {
  1402	        let groups = Self::group_map(&tree.groups);
  1403	        let Some(group) = groups.get(key).copied() else {
  1404	            return div().into_any_element();
  1405	        };
  1406	        let p = cx.theme().palette;
  1407	        let copy = self.copy;
  1408	        let watermark = self.watermarks.watermark_for(&group.key);
  1409	        let baseline = SESSION_WATERMARK_BASE as f64;
  1410	        let collapsed = watermark_rows(&group.sessions, baseline);
  1411	        let visible: WatermarkedRows = watermark_rows(&group.sessions, watermark);
  1412	        let sessions_expanded = visible.sessions_expanded();
  1413	        let mut section =
  1414	            div()
  1415	                .flex()
  1416	                .flex_col()
  1417	                .relative()
  1418	                .mt(px(if depth == 0 { 4.0 } else { ROW_GAP }));
  1419	        // Workspace header row.
  1420	        section = section.child(self.render_workspace_row(
  1421	            group,
  1422	            depth,
  1423	            tree,
  1424	            current_ancestors.contains(&group.key),
  1425	            cx,
  1426	        ));
  1427	        // Workspace insertion zones across the whole section (header +
  1428	        // descendants + sessions), matching the web drop target.
  1429	        if let Some(active) = self.workspace_drag.clone() {
  1430	            let compatible = active.workspace_id != group.key
  1431	                && tree.parents.get(&active.workspace_id).cloned().flatten()
  1432	                    == tree.parents.get(&group.key).cloned().flatten();
  1433	            if compatible && group.workspace_id.is_some() {
  1434	                let workspace_id = group.workspace_id.clone().unwrap_or_default();
  1435	                let marker = active
  1436	                    .over
  1437	                    .as_ref()
  1438	                    .filter(|over| over.id == workspace_id)
  1439	                    .map(|over| over.half);
  1440	                section = section.children(self.drop_zones(
  1441	                    marker,
  1442	                    DropZoneTarget::Workspace { workspace_id },
  1443	                    cx,
  1444	                ));
  1445	            }
  1446	        }
  1447	        if group.expanded {
  1448	            // Descendant workspaces first, then own session rows.
  1449	            let child_keys = tree
  1450	                .children
  1451	                .get(&Some(group.key.clone()))
  1452	                .cloned()
  1453	                .unwrap_or_default();
  1454	            if !child_keys.is_empty() {
  1455	                let mut children_frame = div().flex().flex_col();
  1456	                for child in &child_keys {
  1457	                    children_frame = children_frame.child(self.render_group(
  1458	                        child,
  1459	                        depth + 1,
  1460	                        tree,
  1461	                        current,
  1462	                        current_ancestors,
  1463	                        reveal,
  1464	                        reveal_group,
  1465	                        cx,
  1466	                    ));
  1467	                }
  1468	                section = section.child(children_frame);
  1469	            }
  1470	            for node in &visible.rows {
  1471	                section = section.child(self.render_session_row(
  1472	                    node,
  1473	                    depth + 1,
  1474	                    current,
  1475	                    reveal.filter(|id| reveal_group == Some(group.key.as_str()) && *id == &node.id),
  1476	                    &group.key,
  1477	                    cx,
  1478	                ));
  1479	            }
  1480	            if collapsed.hidden_count > 0 {
  1481	                let label = if sessions_expanded {
  1482	                    copy.t("sessions.collapse")
  1483	                } else {
  1484	                    copy.t_with(
  1485	                        "sessions.expand",
  1486	                        &[("n", visible.hidden_count.to_string().as_str())],
  1487	                    )
  1488	                };
  1489	                let key_owned = group.key.clone();
  1490	                let indent = sidebar::ROW_PADDING
  1491	                    + 16.0
  1492	                    + sidebar::LABEL_GAP
  1493	                    + TREE_INDENT * (depth + 1) as f32;
  1494	                section = section.child(
  1495	                    div()
  1496	                        .id(SharedString::from(format!("overflow:{}", group.key)))
  1497	                        .w_full()
  1498	                        .h(px(28.0))
  1499	                        .flex()
  1500	                        .items_center()
  1501	                        .rounded(px(radius::SM))
  1502	                        .pl(px(indent))
  1503	                        .pr(px(sidebar::ROW_PADDING))
  1504	                        .cursor_pointer()
  1505	                        .text_size(px(12.0))
  1506	                        .text_color(p.alias_label_tertiary)
  1507	                        .hover(move |s| s.text_color(p.alias_label_secondary))
  1508	                        .on_click(cx.listener(move |this, _, _, cx| {
  1509	                            let tree = this.derive_tree();
  1510	                            let groups = Self::group_map(&tree.groups);
  1511	                            if let Some(group) = groups.get(key_owned.as_str()) {
  1512	                                let watermark = this.watermarks.watermark_for(&group.key);
  1513	                                let visible = watermark_rows(&group.sessions, watermark);
  1514	                                this.watermarks.overflow_click(&key_owned, &visible);
  1515	                            }
  1516	                            cx.notify();
  1517	                        }))
  1518	                        .child(label),
  1519	                );
  1520	            }
  1521	        }
  1522	        let _ = p;
  1523	        section.into_any_element()
  1524	    }
  1525	
  1526	    fn render_workspace_row(
  1527	        &mut self,
  1528	        group: &GroupNode,
  1529	        depth: usize,
  1530	        tree: &TreeProjection,
  1531	        contains_current_descendant: bool,
  1532	        cx: &mut Context<Self>,
  1533	    ) -> AnyElement {
  1534	        let p = cx.theme().palette;
  1535	        let key = group.key.clone();
  1536	        let toggle_key = key.clone();
  1537	        let create_key = key.clone();
  1538	        let expanded = group.expanded;
  1539	        let is_workspace = group.workspace_id.is_some();
  1540	        let title = if is_workspace {
  1541	            SharedString::from(group.label.clone())
  1542	        } else {
  1543	            self.copy.t("group.ungrouped")
  1544	        };
  1545	        let workspace_id = group.workspace_id.clone();
  1546	        let can_create = workspace_id.as_ref().is_some_and(|id| {
  1547	            access_allowed(&self.snapshot.workspace_access, id, "session/create")
  1548	        });
  1549	        let can_reorder = workspace_id.as_ref().is_some_and(|id| {
  1550	            access_allowed(
  1551	                &self.snapshot.workspace_access,
  1552	                id,
  1553	                "workspace/insertBefore",
  1554	            )
  1555	        });
  1556	        let menu_open = workspace_id.as_ref().is_some_and(|id| {
  1557	            self.workspace_menu
  1558	                .as_ref()
  1559	                .is_some_and(|(open, _)| open == id)
  1560	        });
  1561	        let row_group = "workspace-project-row";
  1562	        let mut row = div()
  1563	            .id(SharedString::from(format!("workspace:{}", group.key)))
  1564	            .group(row_group)
  1565	            .relative()
  1566	            .flex()
  1567	            .flex_none()
  1568	            .w_full()
  1569	            .h(px(ROW_HEIGHT))
  1570	            .items_center()
  1571	            .min_w_0()
  1572	            .rounded(px(radius::MD))
  1573	            .cursor_pointer()
  1574	            .pl(px(
  1575	                sidebar::ROW_PADDING - view_ring_inset() + TREE_INDENT * depth as f32
  1576	            ))
  1577	            .pr(px(8.0))
  1578	            .gap(px(sidebar::LABEL_GAP))
  1579	            .text_size(px(sidebar::FONT_SIZE))
  1580	            .line_height(px(20.0))
  1581	            .text_color(p.alias_label_primary)
  1582	            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
  1583	            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
  1584	                if event.is_keyboard() {
  1585	                    return;
  1586	                }
  1587	                // Collapsing drops the watermarks of the group and every
  1588	                // descendant so a later expand restarts at the base page.
  1589	                if expanded {
  1590	                    let tree = this.derive_tree();
  1591	                    let root = toggle_key.clone();
  1592	                    this.watermarks
  1593	                        .drop_matching(|key| within_group(key, &root, &tree.parents));
  1594	                }
  1595	                cx.emit(WorkspaceBrowserEvent::SetGroupExpanded {
  1596	                    key: toggle_key.clone(),
  1597	                    expanded: !expanded,
  1598	                });
  1599	            }));
  1600	        if is_workspace {
  1601	            let hover_key = key.clone();
  1602	            row = row.on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
  1603	                if *hovered {
  1604	                    if this.workspace_menu.is_none() {
  1605	                        this.schedule_workspace_hover(hover_key.clone(), cx);
  1606	                    }
  1607	                } else {
  1608	                    this.clear_workspace_hover();
  1609	                    cx.notify();
  1610	                }
  1611	            }));
  1612	        }
  1613	        if is_workspace && group.cwd.is_some() {
  1614	            let menu_id = workspace_id.clone().unwrap_or_default();
  1615	            row = row.on_mouse_down(
  1616	                MouseButton::Right,
  1617	                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
  1618	                    this.workspace_menu = Some((menu_id.clone(), event.position));
  1619	                    this.clear_workspace_hover();
  1620	                    cx.stop_propagation();
  1621	                    cx.notify();
  1622	                }),
  1623	            );
  1624	        }
  1625	        let glyph = if expanded {
  1626	            "folder-open"
  1627	        } else {
  1628	            "folder-close"
  1629	        };
  1630	        let color = if group.contains_current || contains_current_descendant {
  1631	            p.alias_state_business_primary
  1632	        } else {
  1633	            p.alias_label_tertiary
  1634	        };
  1635	        row = row.child(
  1636	            div()
  1637	                .relative()
  1638	                .flex()
  1639	                .flex_none()
  1640	                .w(px(16.0))
  1641	                .h(px(20.0))
  1642	                .items_center()
  1643	                .justify_center()
  1644	                .child(
  1645	                    div()
  1646	                        .group_hover(row_group, |style| style.hidden())
  1647	                        .child(icon(glyph).size(16.0).color(color)),
  1648	                )
  1649	                .child(
  1650	                    div()
  1651	                        .absolute()
  1652	                        .inset_0()
  1653	                        .flex()
  1654	                        .items_center()
  1655	                        .justify_center()
  1656	                        .hidden()
  1657	                        .text_color(p.alias_label_caption)
  1658	                        .group_hover(row_group, |mut style| {
  1659	                            style.visibility = Some(Visibility::Visible);
  1660	                            style
  1661	                        })
  1662	                        .child(
  1663	                            svg()
  1664	                                .path(icon_asset_path("triangle-right-fill", IconWeight::Regular))
  1665	                                .size(px(16.0))
  1666	                                .with_transformation(Transformation::rotate(radians(
  1667	                                    if expanded { 90.0 } else { 0.0 },
  1668	                                ))),
  1669	                        ),
  1670	                ),
  1671	        );
  1672	        row = row.child(dsh_ui_prelude::components::truncated(title).flex_1());
  1673	        if let Some(workspace_id) = workspace_id.clone() {
  1674	            if can_reorder {
  1675	                let drag_workspace_id = workspace_id.clone();
  1676	                row = row.on_mouse_down(
  1677	                    MouseButton::Left,
  1678	                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, _cx| {
  1679	                        if event.click_count > 1 {
  1680	                            return;
  1681	                        }
  1682	                        this.pending_workspace_drag = Some(PendingWorkspaceDrag {
  1683	                            workspace_id: drag_workspace_id.clone(),
  1684	                            origin_y: f32::from(event.position.y),
  1685	                        });
  1686	                    }),
  1687	                );
  1688	            }
  1689	
  1690	            // Hover/menu-open row actions in exact oracle order: workspace
  1691	            // menu ellipsis (16px), then new-chat create (14px). Both use the
  1692	            // 24px button box compensated by -4px margins.
  1693	            let mut actions = div().flex_none().h(px(20.0)).items_center().gap(px(12.0));
  1694	            if !menu_open {
  1695	                actions = actions.hidden().group_hover(row_group, |mut style| {
  1696	                    style.visibility = Some(Visibility::Visible);
  1697	                    style
  1698	                });
  1699	            }
  1700	            if group.cwd.is_some() {
  1701	                let menu_workspace = workspace_id.clone();
  1702	                let aria = self
  1703	                    .copy
  1704	                    .t_with("actions.workspace.aria", &[("name", group.label.as_str())]);
  1705	                actions = actions.child(
  1706	                    div()
  1707	                        .id(SharedString::from(format!(
  1708	                            "workspace-menu-button:{}",
  1709	                            group.key
  1710	                        )))
  1711	                        .flex()
  1712	                        .flex_none()
  1713	                        .items_center()
  1714	                        .justify_center()
  1715	                        .size(px(24.0))
  1716	                        .m(px(-4.0))
  1717	                        .rounded(px(radius::XS))
  1718	                        .cursor_pointer()
  1719	                        .text_color(p.alias_label_tertiary)
  1720	                        .hover(move |s| {
  1721	                            s.bg(p.alias_interactive_bg_hover)
  1722	                                .text_color(p.alias_label_primary)
  1723	                        })
  1724	                        .tooltip(Self::tooltip_text(aria))
  1725	                        .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
  1726	                            cx.stop_propagation();
  1727	                            let anchor = match event {
  1728	                                gpui::ClickEvent::Mouse(mouse) => gpui::point(
  1729	                                    px((f32::from(mouse.down.position.x) - 12.0).max(0.0)),
  1730	                                    px(f32::from(mouse.down.position.y) + 12.0),
  1731	                                ),
  1732	                                gpui::ClickEvent::Keyboard(_) => gpui::point(px(220.0), px(32.0)),
  1733	                            };
  1734	                            this.workspace_menu = Some((menu_workspace.clone(), anchor));
  1735	                            this.clear_workspace_hover();
  1736	                            cx.notify();
  1737	                        }))
  1738	                        .child(icon("ellipsis-outline").size(16.0)),
  1739	                );
  1740	            }
  1741	            if can_create {
  1742	                let wid = workspace_id.clone();
  1743	                let new_label = self.copy.t("actions.newSession");
  1744	                actions = actions.child(
  1745	                    div()
  1746	                        .id(SharedString::from(format!("new-in:{}", group.key)))
  1747	                        .flex()
  1748	                        .flex_none()
  1749	                        .items_center()
  1750	                        .justify_center()
  1751	                        .size(px(24.0))
  1752	                        .m(px(-4.0))
  1753	                        .rounded(px(radius::XS))
  1754	                        .cursor_pointer()
  1755	                        .text_color(p.alias_label_tertiary)
  1756	                        .hover(move |s| {
  1757	                            s.bg(p.alias_interactive_bg_hover)
  1758	                                .text_color(p.alias_label_primary)
  1759	                        })
  1760	                        .tooltip(Self::tooltip_text(new_label))
  1761	                        .on_click(cx.listener(move |_, _, _, cx| {
  1762	                            cx.emit(WorkspaceBrowserEvent::SetGroupExpanded {
  1763	                                key: create_key.clone(),
  1764	                                expanded: true,
  1765	                            });
  1766	                            cx.emit(WorkspaceBrowserEvent::StartSession(wid.clone()));
  1767	                            cx.stop_propagation();
  1768	                        }))
  1769	                        .child(icon("new-chat-outline").size(14.0)),
  1770	                );
  1771	            }
  1772	            row = row.child(actions);
  1773	            if let Some((_, anchor)) = self
  1774	                .workspace_menu
  1775	                .clone()
  1776	                .filter(|(open, _)| Some(open) == group.workspace_id.as_ref())
  1777	            {
  1778	                row = row.child(self.render_workspace_menu(group, anchor, cx));
  1779	            }
  1780	            if self.workspace_hover.as_deref() == Some(group.key.as_str()) && !menu_open {
  1781	                row = row.child(self.render_workspace_hover_card(group, cx));
  1782	            }
  1783	        }
  1784	        let _ = tree;
  1785	        row.into_any_element()
  1786	    }
  1787	
  1788	    fn render_workspace_menu(
  1789	        &self,
  1790	        group: &GroupNode,
  1791	        anchor: gpui::Point<gpui::Pixels>,
  1792	        cx: &mut Context<Self>,
  1793	    ) -> AnyElement {
  1794	        let p = cx.theme().palette;
  1795	        let copy = self.copy;
  1796	        let workspace_id = group.workspace_id.clone().unwrap_or_default();
  1797	        let title = group.label.clone();
  1798	        let path = group.cwd.clone().unwrap_or_default();
  1799	        let can_rename = access_allowed(
  1800	            &self.snapshot.workspace_access,
  1801	            &workspace_id,
  1802	            "workspace/rename",
  1803	        );
  1804	        let can_delete = access_allowed(
  1805	            &self.snapshot.workspace_access,
  1806	            &workspace_id,
  1807	            "workspace/delete",
  1808	        );
  1809	        let locale = self.copy.locale();
  1810	        let reveal_label: SharedString = dsh_client_ui_open_in_app::units::u169a::locales::message(
  1811	            locale,
  1812	            if self.snapshot.finder_available {
  1813	                "menu.finder"
  1814	            } else {
  1815	                "menu.reveal"
  1816	            },
  1817	        )
  1818	        .into();
  1819	        let reveal_enabled = self.snapshot.file_manager_available;
  1820	        let mut list = div()
  1821	            .id(SharedString::from(format!(
  1822	                "workspace-menu:{}",
  1823	                workspace_id
  1824	            )))
  1825	            .flex()
  1826	            .flex_col()
  1827	            .min_w(px(148.0))
  1828	            .py(px(4.0))
  1829	            .rounded(px(12.0))
  1830	            .bg(p.specific_menu)
  1831	            .shadow(cx.theme().elevation_soft(p.alias_border_l2))
  1832	            .on_mouse_down(
  1833	                MouseButton::Left,
  1834	                cx.listener(|_, _, _, cx| cx.stop_propagation()),
  1835	            );
  1836	        let mut row_index = 0usize;
  1837	        let mut menu_row = |list: gpui::Stateful<gpui::Div>,
  1838	                            id: &'static str,
  1839	                            label: SharedString,
  1840	                            glyph: &'static str,
  1841	                            danger: bool,
  1842	                            disabled: bool,
  1843	                            action: WorkspaceBrowserEvent,
  1844	                            cx: &mut Context<Self>| {
  1845	            let color = if disabled {
  1846	                p.alias_label_dimmed
  1847	            } else if danger {
  1848	                p.alias_state_error_primary
  1849	            } else {
  1850	                p.alias_label_primary
  1851	            };
  1852	            let hover = p.alias_interactive_bg_hover;
  1853	            let element = div()
  1854	                .id(SharedString::from(format!(
  1855	                    "workspace-menu-{}-{}",
  1856	                    workspace_id, id
  1857	                )))
  1858	                .flex()
  1859	                .items_center()
  1860	                .gap(px(8.0))
  1861	                .h(px(28.0))
  1862	                .px(px(12.0))
  1863	                .text_size(px(13.0))
  1864	                .line_height(px(18.0))
  1865	                .text_color(color)
  1866	                .when(!disabled, |frame| {
  1867	                    frame
  1868	                        .cursor_pointer()
  1869	                        .hover(move |s| s.bg(hover))
  1870	                        .on_click(cx.listener(move |this, _, _, cx| {
  1871	                            cx.stop_propagation();
  1872	                            this.workspace_menu = None;
  1873	                            cx.emit(action.clone());
  1874	                            cx.notify();
  1875	                        }))
  1876	                })
  1877	                .child(
  1878	                    div()
  1879	                        .flex_none()
  1880	                        .w(px(16.0))
  1881	                        .child(icon(glyph).size(14.0).color(if danger && !disabled {
  1882	                            p.alias_state_error_primary
  1883	                        } else {
  1884	                            p.alias_label_secondary
  1885	                        })),
  1886	                )
  1887	                .child(div().flex_1().min_w_0().child(label));
  1888	            row_index += 1;
  1889	            list.child(element)
  1890	        };
  1891	        if can_rename {
  1892	            list = menu_row(
  1893	                list,
  1894	                "rename",
  1895	                copy.t("rename"),
  1896	                "edit-outline",
  1897	                false,
  1898	                false,
  1899	                WorkspaceBrowserEvent::RenameWorkspaceRequest {
  1900	                    workspace_id: workspace_id.clone(),
  1901	                    display_title: title.clone(),
  1902	                },
  1903	                cx,
  1904	            );
  1905	        }
  1906	        list = menu_row(
  1907	            list,
  1908	            "reveal",
  1909	            reveal_label,
  1910	            "folder-open-outline",
  1911	            false,
  1912	            !reveal_enabled,
  1913	            WorkspaceBrowserEvent::RevealWorkspace {
  1914	                workspace_id: workspace_id.clone(),
  1915	                path: path.clone(),
  1916	            },
  1917	            cx,
  1918	        );
  1919	        if can_delete {
  1920	            list = list.child(
  1921	                div()
  1922	                    .h(px(1.0))
  1923	                    .mx(px(8.0))
  1924	                    .my(px(4.0))
  1925	                    .bg(p.alias_border_l3),
  1926	            );
  1927	            list = menu_row(
  1928	                list,
  1929	                "delete",
  1930	                copy.t("delete.workspace"),
  1931	                "trash-outline",
  1932	                true,
  1933	                false,
  1934	                WorkspaceBrowserEvent::DeleteWorkspaceRequest {
  1935	                    workspace_id: workspace_id.clone(),
  1936	                    display_title: title.clone(),
  1937	                },
  1938	                cx,
  1939	            );
  1940	        }
  1941	        gpui::deferred(
  1942	            gpui::anchored()
  1943	                .position(anchor)
  1944	                .snap_to_window_with_margin(px(12.0))
  1945	                .child(list),
  1946	        )
  1947	        .into_any_element()
  1948	    }
  1949	
  1950	    fn render_workspace_hover_card(&self, group: &GroupNode, cx: &mut Context<Self>) -> AnyElement {
  1951	        let p = cx.theme().palette;
  1952	        let raw_path = group.cwd.clone().unwrap_or_default();
  1953	        let path = abbreviate_home(&raw_path, self.snapshot.home.as_deref());
  1954	        let copied = self.workspace_hover_copied.as_deref() == Some(group.key.as_str());
  1955	        let base = div()
  1956	            .id(SharedString::from(format!(
  1957	                "workspace-hover-card:{}",
  1958	                group.key
  1959	            )))
  1960	            .w(px(244.0))
  1961	            .px(px(16.0))
  1962	            .py(px(12.0))
  1963	            .flex()
  1964	            .flex_col()
  1965	            .gap(px(8.0))
  1966	            .rounded(px(12.0))
  1967	            .bg(p.alias_hovercard_bg)
  1968	            .text_color(p.alias_hovercard_label_primary)
  1969	            .shadow(cx.theme().elevation_soft(p.alias_border_l2));
  1970	        let mut content = if copied {
  1971	            base.items_center().justify_center().child(
  1972	                div()
  1973	                    .text_size(px(14.0))
  1974	                    .line_height(px(20.0))
  1975	                    .child(self.copy.t("hover.copied")),
  1976	            )
  1977	        } else {
  1978	            let mut content = base
  1979	                .child(
  1980	                    div()
  1981	                        .text_size(px(14.0))
  1982	                        .line_height(px(20.0))
  1983	                        .child(group.label.clone()),
  1984	                )
  1985	                .child(
  1986	                    div()
  1987	                        .text_size(px(12.0))
  1988	                        .line_height(px(16.0))
  1989	                        .text_color(p.alias_hovercard_label_secondary)
  1990	                        .child(path),
  1991	                );
  1992	            if let Some(created_at) = group.created_at {
  1993	                content = content.child(
  1994	                    div()
  1995	                        .text_size(px(12.0))
  1996	                        .line_height(px(16.0))
  1997	                        .text_color(p.alias_hovercard_label_secondary)
  1998	                        .child(created_label(self.copy, created_at)),
  1999	                );
  2000	            }
  2001	            content
  2002	        };
  2003	        if !raw_path.is_empty() {
  2004	            let key = group.key.clone();
  2005	            content = content
  2006	                .cursor_pointer()
  2007	                .on_click(cx.listener(move |this, _, _, cx| {
  2008	                    cx.stop_propagation();
  2009	                    this.copy_workspace_hover_path(key.clone(), raw_path.clone(), cx);
  2010	                }));
  2011	        }
  2012	        gpui::deferred(
  2013	            gpui::anchored()
  2014	                .offset(gpui::point(px(8.0), px(0.0)))
  2015	                .snap_to_window_with_margin(px(8.0))
  2016	                .child(content),
  2017	        )
  2018	        .with_priority(2)
  2019	        .into_any_element()
  2020	    }
  2021	
  2022	    /// The structured Session context menu of `session-actions/context-menus.tsx`,
  2023	    /// anchored to the row the secondary click landed on. The access map mirrors
  2024	    /// the endpoints the native shell wires: reading marks stay absent until the
  2025	    /// session-status seam lands, exactly like a refused access snapshot.
  2026	    fn render_session_menu(&self, node: &SessionNode, cx: &mut Context<Self>) -> AnyElement {
  2027	        let p = cx.theme().palette;
  2028	        let copy = self.copy;
  2029	        let access = self
  2030	            .snapshot
  2031	            .session_access
  2032	            .get(&node.id)
  2033	            .cloned()
  2034	            .unwrap_or_default();
  2035	        let context = SessionMenuContext {
  2036	            pinned: node.pinned,
  2037	            archived: node.archived,
  2038	            access,
  2039	            unread: node.completed,
  2040	            reading_ready: false,
  2041	        };
  2042	        let items = resolve_session_menu(&context, copy);
  2043	        let mut list = div()
  2044	            .id(SharedString::from(format!("session-menu:{}", node.id)))
  2045	            .flex()
  2046	            .flex_col()
  2047	            .min_w(px(180.0))
  2048	            .py(px(4.0))
  2049	            .rounded(px(radius::MD))
  2050	            .bg(p.alias_bg_layer_2)
  2051	            .border(px(0.5))
  2052	            .border_color(p.alias_border_l3)
  2053	            .shadow(cx.theme().elevation_soft(p.alias_border_l2))
  2054	            .on_mouse_down(
  2055	                MouseButton::Left,
  2056	                cx.listener(|_, _, _, cx| cx.stop_propagation()),
  2057	            );
  2058	        for entry in items {
  2059	            if entry.separator_before {
  2060	                list = list.child(
  2061	                    div()
  2062	                        .h(px(1.0))
  2063	                        .mx(px(8.0))
  2064	                        .my(px(4.0))
  2065	                        .bg(p.alias_border_l3),
  2066	                );
  2067	            }
  2068	            let glyph = match entry.action {
  2069	                SessionMenuAction::Pin => Some("pin-outline"),
  2070	                SessionMenuAction::Unpin => Some("pin-fill"),
  2071	                SessionMenuAction::Rename => Some("edit-outline"),
  2072	                SessionMenuAction::Fork => Some("branch-outline"),
  2073	                SessionMenuAction::CopySessionId => Some("copy-outline"),
  2074	                SessionMenuAction::Archive => Some("archive-outline"),
  2075	                SessionMenuAction::Unarchive => Some("unarchive-outline"),
  2076	                SessionMenuAction::MarkRead | SessionMenuAction::MarkUnread => None,
  2077	            };
  2078	            let session_id = node.id.clone();
  2079	            let title = node.title.clone();
  2080	            let action = entry.action;
  2081	            let disabled = entry.disabled;
  2082	            let hover = p.alias_interactive_bg_hover;
  2083	            list = list.child(
  2084	                div()
  2085	                    .id(SharedString::from(format!(
  2086	                        "session-menu-{}-{}",
  2087	                        node.id, entry.id
  2088	                    )))
  2089	                    .flex()
  2090	                    .items_center()
  2091	                    .gap(px(8.0))
  2092	                    .h(px(28.0))
  2093	                    .px(px(12.0))
  2094	                    .text_size(px(13.0))
  2095	                    .line_height(px(18.0))
  2096	                    .text_color(if disabled {
  2097	                        p.alias_label_caption
  2098	                    } else {
  2099	                        p.alias_label_primary
  2100	                    })
  2101	                    .when(!disabled, |frame| {
  2102	                        frame
  2103	                            .cursor_pointer()
  2104	                            .hover(move |s| s.bg(hover))
  2105	                            .on_click(cx.listener(move |this, _, _, cx| {
  2106	                                cx.stop_propagation();
  2107	                                this.session_menu = None;
  2108	                                match action {
  2109	                                    SessionMenuAction::Pin => {
  2110	                                        cx.emit(WorkspaceBrowserEvent::PinSession(
  2111	                                            session_id.clone(),
  2112	                                        ));
  2113	                                    }
  2114	                                    SessionMenuAction::Unpin => {
  2115	                                        cx.emit(WorkspaceBrowserEvent::UnpinSession(
  2116	                                            session_id.clone(),
  2117	                                        ));
  2118	                                    }
  2119	                                    SessionMenuAction::Archive => {
  2120	                                        cx.emit(WorkspaceBrowserEvent::ArchiveSession(
  2121	                                            session_id.clone(),
  2122	                                        ));
  2123	                                    }
  2124	                                    SessionMenuAction::Unarchive => {
  2125	                                        cx.emit(WorkspaceBrowserEvent::UnarchiveSession(
  2126	                                            session_id.clone(),
  2127	                                        ));
  2128	                                    }
  2129	                                    SessionMenuAction::Rename => {
  2130	                                        cx.emit(WorkspaceBrowserEvent::RenameSessionRequest {
  2131	                                            session_id: session_id.clone(),
  2132	                                            current_title: title.clone(),
  2133	                                        });
  2134	                                    }
  2135	                                    SessionMenuAction::CopySessionId => {
  2136	                                        cx.emit(WorkspaceBrowserEvent::CopySessionId(
  2137	                                            session_id.clone(),
  2138	                                        ));
  2139	                                    }
  2140	                                    SessionMenuAction::Fork => {
  2141	                                        cx.emit(WorkspaceBrowserEvent::ForkSession(
  2142	                                            session_id.clone(),
  2143	                                        ));
  2144	                                    }
  2145	                                    SessionMenuAction::MarkRead | SessionMenuAction::MarkUnread => {
  2146	                                    }
  2147	                                }
  2148	                                cx.notify();
  2149	                            }))
  2150	                    })
  2151	                    .child(div().flex_none().w(px(16.0)).children(
  2152	                        glyph.map(|glyph| icon(glyph).size(14.0).color(p.alias_label_secondary)),
  2153	                    ))
  2154	                    .child(div().flex_1().min_w_0().child(entry.label.clone())),
  2155	            );
  2156	        }
  2157	        // Deferred paint lifts the card above the rows that follow it in
  2158	        // tree order; anchored keeps it inside the window while using the
  2159	        // row-end layout position as its anchor, the same composition the
  2160	        // web menu achieves with a portal at the pointer.
  2161	        gpui::deferred(
  2162	            gpui::anchored()
  2163	                .offset(gpui::point(px(0.0), px(16.0)))
  2164	                .child(list),
  2165	        )
  2166	        .into_any_element()
  2167	    }
  2168	
  2169	    // ---- list bodies ----------------------------------------------------------
  2170	
  2171	    fn render_empty_state(&self, cx: &mut Context<Self>) -> AnyElement {
  2172	        let p = cx.theme().palette;
  2173	        let copy = self.copy;
  2174	        let archived_only = self.snapshot.archived_filter == ArchivedFilter::Only;
  2175	        let mut frame = div()
  2176	            .flex()
  2177	            .flex_col()
  2178	            .items_center()
  2179	            .gap(px(8.0))
  2180	            .mt(px(80.0))
  2181	            .px(px(12.0))
  2182	            .text_color(p.alias_label_tertiary)
  2183	            .text_size(px(13.0))
  2184	            .line_height(px(20.0));
  2185	        frame = frame.child(
  2186	            div().mb(px(4.0)).text_color(p.alias_label_caption).child(
  2187	                icon(if archived_only {
  2188	                    "archive-outline"
  2189	                } else {
  2190	                    "queue-outline"
  2191	                })
  2192	                .size(24.0),
  2193	            ),
  2194	        );
  2195	        frame = frame.child(if archived_only {
  2196	            copy.t("empty.noneArchived")
  2197	        } else {
  2198	            copy.t("empty.none")
  2199	        });
  2200	        if archived_only {
  2201	            frame = frame.child(
  2202	                div()
  2203	                    .id("empty-view-others")
  2204	                    .cursor_pointer()
  2205	                    .text_color(p.alias_link)
  2206	                    .on_click(cx.listener(|_, _, _, cx| {
  2207	                        cx.emit(WorkspaceBrowserEvent::SetArchivedFilter(
  2208	                            ArchivedFilter::Default,
  2209	                        ));
  2210	                    }))
  2211	                    .child(copy.t("empty.viewOthers")),
  2212	            );
  2213	        }
  2214	        frame.into_any_element()
  2215	    }
  2216	
  2217	    fn render_tree_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
  2218	        self.sync_watermarks();
  2219	        let tree = self.derive_tree();
  2220	        let current = self.current_session();
  2221	        let reveal = self.chrome.reveal_session_id().cloned();
  2222	        let reveal_group = compute_reveal_group(
  2223	            &tree.workspaces,
  2224	            reveal.as_ref(),
  2225	            self.snapshot.workspace_ready,
  2226	        );
  2227	        let mut body = div().relative().flex().flex_col().flex_1().min_h_0();
  2228	        // The list-start workspace insertion strip.
  2229	        let first_root = tree.roots.first().and_then(|key| {
  2230	            Self::group_map(&tree.groups)
  2231	                .get(key.as_str())
  2232	                .and_then(|group| group.workspace_id.clone())
  2233	        });
  2234	        let at_list_start = first_root.as_ref().is_some_and(|id| {
  2235	            self.workspace_drag
  2236	                .as_ref()
  2237	                .and_then(|drag| drag.over.as_ref())
  2238	                .is_some_and(|over| over.id == *id && over.half == DropHalf::Before)
  2239	        });
  2240	        if at_list_start {
  2241	            body = body.child(
  2242	                div()
  2243	                    .absolute()
  2244	                    .top(px(-8.0))
  2245	                    .left_0()
  2246	                    .right_0()
  2247	                    .h(px(2.0))
  2248	                    .bg(cx.theme().palette.alias_state_business_primary),
  2249	            );
  2250	        }
  2251	        let mut list = div().flex().flex_col().flex_1().min_h_0().pb(px(16.0));
  2252	        if tree.groups.is_empty() {
  2253	            list = list.child(self.render_empty_state(cx));
  2254	        }
  2255	        let current_group = current
  2256	            .as_ref()
  2257	            .map(|id| crate::units::u163a::tree::owning_group_key(&tree.workspaces, id));
  2258	        let current_ancestors: HashSet<String> =
  2259	            ancestor_chain(current_group.as_deref(), &tree.parents)
  2260	                .into_iter()
  2261	                .collect();
  2262	        for root in tree.roots.clone() {
  2263	            list = list.child(self.render_group(
  2264	                &root,
  2265	                0,
  2266	                &tree,
  2267	                current.as_ref(),
  2268	                &current_ancestors,
  2269	                reveal.as_ref(),
  2270	                reveal_group.as_deref(),
  2271	                cx,
  2272	            ));
  2273	        }
  2274	        body.child(list).into_any_element()
  2275	    }
  2276	
  2277	    fn render_flat_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
  2278	        let flat_ids = self.ordered_flat();
  2279	        let rows = derive_flat(
  2280	            &self.snapshot.list,
  2281	            &flat_ids,
  2282	            &self.row_state(),
  2283	            &self.snapshot.statuses,
  2284	        );
  2285	        let current = self.current_session();
  2286	        let reveal = self.chrome.reveal_session_id().cloned();
  2287	        let mut list = div().flex().flex_col().flex_1().min_h_0().pb(px(16.0));
  2288	        if rows.is_empty() {
  2289	            list = list.child(self.render_empty_state(cx));
  2290	        }
  2291	        for node in rows {
  2292	            list = list.child(self.render_session_row(
  2293	                &node,
  2294	                0,
  2295	                current.as_ref(),
  2296	                reveal.as_ref().filter(|id| **id == node.id),
  2297	                FLAT_SESSION_ORDER_KEY,
  2298	                cx,
  2299	            ));
  2300	        }
  2301	        list.into_any_element()
  2302	    }
  2303	
  2304	    fn render_search_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
  2305	        let p = cx.theme().palette;
  2306	        let copy = self.copy;
  2307	        let query = self.chrome.normalized_query();
  2308	        let remote = self.remote.current_for(&query);
  2309	        let content = ContentSearchPage {
  2310	            items: remote.items.clone(),
  2311	            has_more: remote.has_more,
  2312	        };
  2313	        let index: TextSearchIndex<SessionSummary> = session_search_index(
  2314	            &self.snapshot.list,
  2315	            &self.snapshot.workspaces,
  2316	            &self.snapshot.archived_session_ids,
  2317	            self.snapshot.archived_filter,
  2318	        );
  2319	        let results = derive_search_results(
  2320	            &self.snapshot.list,
  2321	            &self.snapshot.workspaces,
  2322	            &query,
  2323	            &self.snapshot.archived_session_ids,
  2324	            self.snapshot.archived_filter,
  2325	            &self.snapshot.statuses,
  2326	            &content,
  2327	            self.snapshot.search_result_limit,
  2328	            &index,
  2329	        );
  2330	        let pending = remote.status == RemoteSearchStatus::Loading;
  2331	        let current = self.current_session();
  2332	        let mut list = div().flex().flex_col().flex_1().min_h_0();
  2333	        let mut tree = div().flex().flex_col();
  2334	        for result in &results.items {
  2335	            tree = tree.child(self.render_search_result_row(result, current.as_ref(), cx));
  2336	        }
  2337	        list = list.child(tree);
  2338	        if pending {
  2339	            // Two skeleton rows on an empty list, one when local matches show.
  2340	            let count = if results.items.is_empty() { 2 } else { 1 };
  2341	            let mut skeletons = div().flex().flex_col();
  2342	            for index in 0..count {
  2343	                skeletons = skeletons.child(render_skeleton_row(index, cx));
  2344	            }
  2345	            list = list.child(skeletons);
  2346	        }
  2347	        if !pending && results.items.is_empty() {
  2348	            list = list.child(
  2349	                div()
  2350	                    .px(px(12.0))
  2351	                    .py(px(16.0))
  2352	                    .text_size(px(13.0))
  2353	                    .text_color(p.alias_label_tertiary)
  2354	                    .child(copy.t("search.noMatches")),
  2355	            );
  2356	        }
  2357	        if results.has_more {
  2358	            list = list.child(
  2359	                div()
  2360	                    .px(px(12.0))
  2361	                    .py(px(10.0))
  2362	                    .text_size(px(12.0))
  2363	                    .line_height(px(18.0))
  2364	                    .text_color(p.alias_label_tertiary)
  2365	                    .child(copy.t_with(
  2366	                        "search.hasMore",
  2367	                        &[("n", self.snapshot.search_result_limit.to_string().as_str())],
  2368	                    )),
  2369	            );
  2370	        }
  2371	        list.into_any_element()
  2372	    }
  2373	
  2374	    fn render_search_result_row(
  2375	        &mut self,
  2376	        result: &crate::units::u163a::tree::SearchResultNode,
  2377	        current: Option<&SessionId>,
  2378	        cx: &mut Context<Self>,
  2379	    ) -> AnyElement {
  2380	        let p = cx.theme().palette;
  2381	        let copy = self.copy;
  2382	        let selected = current == Some(&result.id);
  2383	        let id = result.id.clone();
  2384	        let title = if result.title.is_empty() {
  2385	            copy.t("session.untitled")
  2386	        } else {
  2387	            SharedString::from(result.title.clone())
  2388	        };
  2389	        let node_like = SessionNode {
  2390	            id: result.id.clone(),
  2391	            blank: false,
  2392	            pending_interaction: result.pending_interaction,
  2393	            running: result.running,
  2394	            running_subagent_count: result.running_subagent_count,
  2395	            completed: result.completed,
  2396	            failed: result.failed,
  2397	            archived: result.archived,
  2398	            ..SessionNode::default()
  2399	        };
  2400	        let activity = activity_of(&node_like);
  2401	        let mut row = div()
  2402	            .id(SharedString::from(format!("search-result:{}", result.id)))
  2403	            .flex()
  2404	            .flex_none()
  2405	            .w_full()
  2406	            .min_h(px(48.0))
  2407	            .items_center()
  2408	            .min_w_0()
  2409	            .mt(px(ROW_GAP))
  2410	            .rounded(px(radius::SM))
  2411	            .cursor_pointer()
  2412	            .px(px(sidebar::ROW_PADDING))
  2413	            .py(px(6.0))
  2414	            .gap(px(sidebar::LABEL_GAP))
  2415	            .text_size(px(sidebar::FONT_SIZE))
  2416	            .line_height(px(20.0))
  2417	            .text_color(p.alias_label_primary)
  2418	            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
  2419	            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
  2420	                if event.is_keyboard() {
  2421	                    return;
  2422	                }
  2423	                this.open_search_result(&id, cx);
  2424	            }));
  2425	        if selected {
  2426	            row = row.bg(p.alias_interactive_bg_hover);
  2427	        }
  2428	        row = row.child(
  2429	            div()
  2430	                .flex()
  2431	                .flex_none()
  2432	                .w(px(16.0))
  2433	                .h(px(20.0))
  2434	                .items_center()
  2435	                .justify_center()
  2436	                .children(
  2437	                    (!result.archived)
  2438	                        .then(|| activity_marker(activity, cx))
  2439	                        .flatten(),
  2440	                ),
  2441	        );
  2442	        let mut text = div().flex().flex_col().flex_1().min_w_0();
  2443	        text = text.child(
  2444	            div()
  2445	                .flex()
  2446	                .items_center()
  2447	                .gap(px(6.0))
  2448	                .child(dsh_ui_prelude::components::truncated(title).flex_1())
  2449	                .child(
  2450	                    dsh_ui_prelude::components::truncated(result.workspace.clone())
  2451	                        .max_w(relative(0.4))
  2452	                        .text_size(px(10.0))
  2453	                        .line_height(px(16.0))
  2454	                        .text_color(p.alias_label_tertiary),
  2455	                ),
  2456	        );
  2457	        if let Some(snippet) = &result.snippet {
  2458	            text = text.child(
  2459	                dsh_ui_prelude::components::truncated(snippet.clone())
  2460	                    .text_size(px(12.0))
  2461	                    .line_height(px(18.0))
  2462	                    .text_color(p.alias_label_tertiary),
  2463	            );
  2464	        }
  2465	        row = row.child(text);
  2466	        // Archived results offer in-place restore.
  2467	        if result.archived {
  2468	            let restore_id = result.id.clone();
  2469	            row = row.child(
  2470	                div()
  2471	                    .id(SharedString::from(format!("unarchive:{}", result.id)))
  2472	                    .flex()
  2473	                    .flex_none()
  2474	                    .items_center()
  2475	                    .justify_center()
  2476	                    .size(px(24.0))
  2477	                    .rounded(px(radius::SM))
  2478	                    .cursor_pointer()
  2479	                    .text_color(p.alias_label_secondary)
  2480	                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
  2481	                    .on_click(cx.listener(move |_, _, _, cx| {
  2482	                        cx.emit(WorkspaceBrowserEvent::UnarchiveSession(restore_id.clone()));
  2483	                        cx.stop_propagation();
  2484	                    }))
  2485	                    .child(icon("unarchive-outline").size(14.0)),
  2486	            );
  2487	        }
  2488	        row.into_any_element()
  2489	    }
  2490	}
  2491	
  2492	#[derive(Clone)]
  2493	enum DropZoneTarget {
  2494	    Session { node_id: SessionId, blank: bool },
  2495	    Workspace { workspace_id: WorkspaceId },
  2496	}
  2497	
  2498	impl DropZoneTarget {
  2499	    fn id(&self) -> String {
  2500	        match self {
  2501	            Self::Session { node_id, .. } => format!("s-{node_id}"),
  2502	            Self::Workspace { workspace_id } => format!("w-{workspace_id}"),
  2503	        }
  2504	    }
  2505	}
  2506	
  2507	struct TreeProjection {
  2508	    workspaces: Vec<WorkspaceView>,
  2509	    parents: HashMap<String, Option<WorkspaceId>>,
  2510	    groups: Vec<GroupNode>,
  2511	    children: HashMap<Option<String>, Vec<String>>,
  2512	    roots: Vec<String>,
  2513	    ungrouped: Vec<SessionId>,
  2514	}
  2515	
  2516	fn activity_of(node: &SessionNode) -> SessionActivityKind {
  2517	    if node.pending_interaction.is_some() {
  2518	        SessionActivityKind::Waiting
  2519	    } else if node.failed {
  2520	        SessionActivityKind::Failed
  2521	    } else if node.completed {
  2522	        SessionActivityKind::Unread
  2523	    } else if node.running || node.running_subagent_count > 0 {
  2524	        SessionActivityKind::Running
  2525	    } else {
  2526	        SessionActivityKind::Idle
  2527	    }
  2528	}
  2529	
  2530	#[derive(Clone, Copy, PartialEq)]
  2531	enum SessionActivityKind {
  2532	    Idle,
  2533	    Running,
  2534	    Waiting,
  2535	    Unread,
  2536	    Failed,
  2537	}
  2538	
  2539	fn activity_marker(activity: SessionActivityKind, cx: &App) -> Option<AnyElement> {
  2540	    let p = cx.theme().palette;
  2541	    let color = match activity {
  2542	        SessionActivityKind::Idle => return None,
  2543	        SessionActivityKind::Running => {
  2544	            use dsh_ui_prelude::gpui::{Animation, Transformation, radians, svg};
  2545	            use dsh_ui_prelude::icons::{IconWeight, icon_asset_path};
  2546	            use std::f32::consts::TAU;
  2547	            return Some(
  2548	                svg()
  2549	                    .path(icon_asset_path("loading-outline", IconWeight::Regular))
  2550	                    .size(px(10.0))
  2551	                    .text_color(p.alias_label_tertiary)
  2552	                    .with_animation(
  2553	                        "session-running",
  2554	                        Animation::new(Duration::from_millis(1500)).repeat(),
  2555	                        |glyph, progress| {
  2556	                            glyph.with_transformation(Transformation::rotate(radians(
  2557	                                progress * TAU,
  2558	                            )))
  2559	                        },
  2560	                    )
  2561	                    .into_any_element(),
  2562	            );
  2563	        }
  2564	        SessionActivityKind::Waiting => p.alias_state_warn_primary,
  2565	        SessionActivityKind::Unread => p.alias_state_success_primary,
  2566	        SessionActivityKind::Failed => p.alias_state_error_primary,
  2567	    };
  2568	    Some(
  2569	        div()
  2570	            .size(px(6.0))
  2571	            .rounded_full()
  2572	            .bg(color)
  2573	            .into_any_element(),
  2574	    )
  2575	}
  2576	
  2577	fn render_skeleton_row(index: usize, cx: &App) -> AnyElement {
  2578	    let p = cx.theme().palette;
  2579	    let skeleton = p.alias_bg_skeleton;
  2580	    let bar = |width: f32, height: f32| {
  2581	        div()
  2582	            .w(relative(width))
  2583	            .h(px(height))
  2584	            .rounded(px(radius::XS))
  2585	            .bg(skeleton)
  2586	            .with_animation(
  2587	                SharedString::from(format!("search-skeleton-{index}")),
  2588	                gpui::Animation::new(Duration::from_millis(2000)).repeat(),
  2589	                move |bar, progress| {
  2590	                    // 0%→1, 40%→0.6, 80-100%→1: triangular opacity pulse.
  2591	                    let t = progress;
  2592	                    let opacity = if t < 0.4 {
  2593	                        1.0 - (t / 0.4) * 0.4
  2594	                    } else if t < 0.8 {
  2595	                        0.6 + ((t - 0.4) / 0.4) * 0.4
  2596	                    } else {
  2597	                        1.0
  2598	                    };
  2599	                    bar.opacity(opacity)
  2600	                },
  2601	            )
  2602	    };
  2603	    div()
  2604	        .flex()
  2605	        .items_start()
  2606	        .gap(px(sidebar::LABEL_GAP))
  2607	        .min_h(px(48.0))
  2608	        .px(px(sidebar::ROW_PADDING))
  2609	        .pt(px(6.0))
  2610	        .pb(px(7.0))
  2611	        .child(div().flex_none().size(px(16.0)).rounded_full().bg(skeleton))
  2612	        .child(
  2613	            div()
  2614	                .flex()
  2615	                .flex_col()
  2616	                .flex_1()
  2617	                .min_w_0()
  2618	                .gap(px(6.0))
  2619	                .child(bar(0.65, 16.0))
  2620	                .child(bar(0.9, 13.0)),
  2621	        )
  2622	        .into_any_element()
  2623	}
  2624	
  2625	struct BrowserTooltip(SharedString);
  2626	
  2627	impl Render for BrowserTooltip {
  2628	    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
  2629	        let theme = cx.theme();
  2630	        let p = theme.palette;
  2631	        div()
  2632	            .px(px(8.0))
  2633	            .py(px(4.0))
  2634	            .rounded(px(radius::SM))
  2635	            .bg(p.alias_button_elevated_fill)
  2636	            .shadow(theme.elevation_soft(p.alias_border_l2))
  2637	            .text_size(px(12.0))
  2638	            .line_height(px(18.0))
  2639	            .text_color(p.alias_label_primary)
  2640	            .child(self.0.clone())
  2641	    }
  2642	}
  2643	
  2644	/// The focus ring clips inside animated/rounded containers (`.iconButton`
  2645	/// keeps its ring inside): the sidebar row padding compensates the ring width.
  2646	pub(crate) fn view_ring_inset() -> f32 {
  2647	    dsh_ui_prelude::metrics::focus::RING_WIDTH
  2648	}
  2649	
  2650	impl Focusable for WorkspaceBrowser {
  2651	    fn focus_handle(&self, cx: &App) -> FocusHandle {
  2652	        self.search_input.read(cx).focus_handle(cx)
  2653	    }
  2654	}
  2655	
  2656	impl Render for WorkspaceBrowser {
  2657	    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
  2658	        // State commits the web component performs during render/effects.
  2659	        let effects = self.chrome.commit_search_request(
  2660	            self.snapshot.search_request,
  2661	            self.snapshot.wide,
  2662	            false,
  2663	        );
  2664	        self.apply_chrome_effects(effects, window, cx);
  2665	        self.sync_remote_search(cx);
  2666	        // Blank-pinning preservation: while the baseline is incomplete, keep
  2667	        // saved members; once ready, sync orders the blank moved in.
  2668	        if self.snapshot.list.phase == crate::units::u163a::model::SnapshotPhase::Ready
  2669	            && self.snapshot.order_by == SessionOrderBy::Manual
  2670	        {
  2671	            if let Some(blank) = self.current_blank() {
  2672	                let active = self.active_orders();
  2673	                if !self.snapshot.workspace_ready {
  2674	                    let changed = crate::units::u165c::ordering::blank_pin_preservation_changes(
  2675	                        &active,
  2676	                        &self.snapshot.session_order_by_account,
  2677	                        &blank,
  2678	                        self.snapshot.workspace_phase_ready,
  2679	                    );
  2680	                    if !changed.is_empty() {
  2681	                        cx.emit(WorkspaceBrowserEvent::SyncSessionOrders(changed));
  2682	                    }
  2683	                } else if crate::units::u165c::ordering::blank_orders_moved(
  2684	                    &active,
  2685	                    &self.snapshot.session_order_by_account,
  2686	                    &blank,
  2687	                ) {
  2688	                    cx.emit(WorkspaceBrowserEvent::SyncSessionOrders(active));
  2689	                }
  2690	            }
  2691	        }
  2692	        // Retain the rendered account keys once the workspace stream is ready.
  2693	        if self.snapshot.workspace_phase_ready {
  2694	            let mut keys = vec![UNGROUPED_KEY.to_owned(), FLAT_SESSION_ORDER_KEY.to_owned()];
  2695	            keys.extend(
  2696	                self.snapshot
  2697	                    .workspaces
  2698	                    .iter()
  2699	                    .map(|workspace| workspace.workspace_id.clone()),
  2700	            );
  2701	            cx.emit(WorkspaceBrowserEvent::RetainAccountKeys(keys));
  2702	        }
  2703	        // Auto-expand the current session's group once unless explicitly set.
  2704	        let tree = self.derive_tree();
  2705	        let current = self.current_session();
  2706	        if let Some(current) = &current {
  2707	            if self.snapshot.workspace_ready {
  2708	                let group_key =
  2709	                    crate::units::u163a::tree::owning_group_key(&tree.workspaces, current);
  2710	                if current_group_needs_expansion(
  2711	                    Some(group_key.as_str()),
  2712	                    &self.snapshot.group_expansion,
  2713	                )
  2714	                .is_some()
  2715	                {
  2716	                    cx.emit(WorkspaceBrowserEvent::SetGroupExpanded {
  2717	                        key: group_key,
  2718	                        expanded: true,
  2719	                    });
  2720	                }
  2721	            }
  2722	        }
  2723	        // Expand groups along the reveal target's chain.
  2724	        let reveal = self.chrome.reveal_session_id().cloned();
  2725	        if let Some(reveal_id) = &reveal {
  2726	            let reveal_group = compute_reveal_group(
  2727	                &tree.workspaces,
  2728	                Some(reveal_id),
  2729	                self.snapshot.workspace_ready,
  2730	            );
  2731	            for key in groups_to_expand_for_reveal(
  2732	                reveal_group.as_deref(),
  2733	                &self.snapshot.group_expansion,
  2734	                &tree.parents,
  2735	            ) {
  2736	                cx.emit(WorkspaceBrowserEvent::SetGroupExpanded {
  2737	                    key,
  2738	                    expanded: true,
  2739	                });
  2740	            }
  2741	        }
  2742	        // Rail expand-and-focus completion after the column slide.
  2743	        if self.snapshot.wide && self.chrome.search_on_expand() {
  2744	            self.expand_timer_generation = self.expand_timer_generation.wrapping_add(1);
  2745	            let generation = self.expand_timer_generation;
  2746	            cx.spawn(async move |view, cx| {
  2747	                Timer::after(Duration::from_millis(EXPAND_SLIDE_MS)).await;
  2748	                let _ = view.update(cx, |this, cx| {
  2749	                    if this.expand_timer_generation != generation {
  2750	                        return;
  2751	                    }
  2752	                    if this.snapshot.wide {
  2753	                        let effects = this.chrome.complete_search_on_expand();
  2754	                        if effects.focus_search {
  2755	                            this.pending_focus_search = true;
  2756	                        }
  2757	                        cx.notify();
  2758	                    }
  2759	                });
  2760	            })
  2761	            .detach();
  2762	        }
  2763	        if self.pending_focus_search {
  2764	            self.pending_focus_search = false;
  2765	            let focus = self.search_input.read(cx).focus_handle(cx);
  2766	            focus.focus(window);
  2767	        }
  2768	
  2769	        let wide = self.snapshot.wide;
  2770	        let searching = !self.chrome.normalized_query().is_empty();
  2771	        let p = cx.theme().palette;
  2772	        let mut root = div()
  2773	            .relative()
  2774	            .flex()
  2775	            .flex_col()
  2776	            .flex_1()
  2777	            .min_h_0()
  2778	            .min_w_0()
  2779	            .overflow_hidden()
  2780	            .text_color(p.alias_label_primary)
  2781	            // In-flight reorder gestures: pending drags promote past the
  2782	            // movement threshold; releasing commits the last marker.
  2783	            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
  2784	                let y = f32::from(event.position.y);
  2785	                if let Some(pending) = this.pending_drag.clone() {
  2786	                    if event.dragging() && (y - pending.origin_y).abs() > DRAG_THRESHOLD {
  2787	                        this.drag = Some(DragState {
  2788	                            account_key: pending.account_key.clone(),
  2789	                            session_id: pending.session_id.clone(),
  2790	                            pinned: pending.pinned,
  2791	                            over: None,
  2792	                        });
  2793	                        this.pending_drag = None;
  2794	                        cx.notify();
  2795	                    } else if !event.dragging() {
  2796	                        this.pending_drag = None;
  2797	                    }
  2798	                }
  2799	                if let Some(pending) = this.pending_workspace_drag.clone() {
  2800	                    if event.dragging() && (y - pending.origin_y).abs() > DRAG_THRESHOLD {
  2801	                        this.workspace_drag = Some(WorkspaceDragState {
  2802	                            workspace_id: pending.workspace_id.clone(),
  2803	                            over: None,
  2804	                        });
  2805	                        this.pending_workspace_drag = None;
  2806	                        cx.notify();
  2807	                    } else if !event.dragging() {
  2808	                        this.pending_workspace_drag = None;
  2809	                    }
  2810	                }
  2811	            }))
  2812	            .on_mouse_up(
  2813	                MouseButton::Left,
  2814	                cx.listener(|this, _, _, cx| {
  2815	                    this.pending_drag = None;
  2816	                    this.pending_workspace_drag = None;
  2817	                    let session_commit = this
  2818	                        .drag
  2819	                        .clone()
  2820	                        .and_then(|drag| drag.over.clone().map(|over| (drag, over)));
  2821	                    if let Some((drag, over)) = session_commit {
  2822	                        this.commit_session_drag(drag, over, cx);
  2823	                    } else if this.drag.is_some() {
  2824	                        this.drag = None;
  2825	                        cx.notify();
  2826	                    }
  2827	                    let workspace_commit = this
  2828	                        .workspace_drag
  2829	                        .clone()
  2830	                        .and_then(|drag| drag.over.clone().map(|over| (drag, over)));
  2831	                    if let Some((drag, over)) = workspace_commit {
  2832	                        this.commit_workspace_drag(drag, over, cx);
  2833	                    } else if this.workspace_drag.is_some() {
  2834	                        this.workspace_drag = None;
  2835	                        cx.notify();
  2836	                    }
  2837	                }),
  2838	            );
  2839	        // Any press outside the row menu dismisses it; the row secondary
  2840	        // handler stops propagation so reopening never self-dismisses.
  2841	        root = root
  2842	            .on_mouse_down(
  2843	                MouseButton::Left,
  2844	                cx.listener(|this, _, _, cx| {
  2845	                    let session = this.session_menu.take().is_some();
  2846	                    let workspace = this.workspace_menu.take().is_some();
  2847	                    if session || workspace {
  2848	                        cx.notify();
  2849	                    }
  2850	                }),
  2851	            )
  2852	            .on_mouse_down(
  2853	                MouseButton::Right,
  2854	                cx.listener(|this, _, _, cx| {
  2855	                    let session = this.session_menu.take().is_some();
  2856	                    let workspace = this.workspace_menu.take().is_some();
  2857	                    if session || workspace {
  2858	                        cx.notify();
  2859	                    }
  2860	                }),
  2861	            );
  2862	        root = root.child(self.render_section_header(cx));
  2863	        if !wide {
  2864	            root = root.child(self.render_rail_search(cx));
  2865	        }
  2866	        // The list area: search results replace the list while the query is
  2867	        // non-empty; otherwise flat or grouped by the selected grouping.
  2868	        let body = if !wide {
  2869	            None
  2870	        } else if searching {
  2871	            Some(self.render_search_body(cx))
  2872	        } else if self.snapshot.group_by == SessionGroupBy::Flat {
  2873	            Some(self.render_flat_body(cx))
  2874	        } else {
  2875	            Some(self.render_tree_body(cx))
  2876	        };
  2877	        let mut list_area = div()
  2878	            .flex()
  2879	            .flex_col()
  2880	            .flex_1()
  2881	            .min_h_0()
  2882	            .overflow_hidden()
  2883	            .id("workspace-list-area")
  2884	            .track_scroll(&self.scroll)
  2885	            .on_scroll_wheel(|_, window, _| window.refresh());
  2886	        if let Some(body) = body {
  2887	            list_area = list_area.child(div().flex().flex_col().flex_1().min_h_0().child(body));
  2888	        }
  2889	        root = root.child(list_area);
  2890	        if self.menu_open && wide {
  2891	            root = root.child(self.render_view_options_menu(cx));
  2892	        }
  2893	        root
  2894	    }
  2895	}
