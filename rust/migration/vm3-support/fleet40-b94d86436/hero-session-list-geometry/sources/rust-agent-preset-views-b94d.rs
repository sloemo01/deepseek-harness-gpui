     1	//! Native GPUI renderings of `AgentPresetLabel`, `CreatePluginMenuItem`,
     2	//! `AgentPresetSeat`, `AgentPresetSection` and `PresetGuideDialog`.
     3	//!
     4	//! Views take snapshots and callbacks only (the slot `inject` face); the
     5	//! controllers owning roster reads and Host writes live outside this unit.
     6	
     7	use std::rc::Rc;
     8	use std::time::Duration;
     9	
    10	use dsh_ui_prelude::gpui::prelude::*;
    11	use dsh_ui_prelude::gpui::{
    12	    self, Animation, AnimationExt, AnyElement, App, Context, Entity, FocusHandle, Focusable,
    13	    KeyDownEvent, ScrollHandle, SharedString, Window, div, px, relative,
    14	};
    15	use dsh_ui_prelude::metrics::{motion, radius};
    16	use dsh_ui_prelude::{ActiveTheme, Elevation, FocusRing, icon};
    17	
    18	use super::copy::AgentPresetCopy;
    19	use super::model::{self, *};
    20	use super::style;
    21	
    22	/// Callback with no argument (`load`, `closeView`, `introduced`, `startCreatorDraft`).
    23	pub type Action = Rc<dyn Fn(&mut Window, &mut App)>;
    24	/// Callback over a preset id (`select`, `view`, `makeDefault`).
    25	pub type IdAction = Rc<dyn Fn(&str, &mut Window, &mut App)>;
    26	
    27	#[derive(Clone)]
    28	struct TextTooltip(SharedString);
    29	
    30	impl Render for TextTooltip {
    31	    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    32	        let p = cx.theme().palette;
    33	        div()
    34	            .max_w(px(360.0))
    35	            .px(px(8.0))
    36	            .py(px(4.0))
    37	            .rounded(px(radius::SM))
    38	            .bg(p.alias_tooltip_bg)
    39	            .text_color(p.alias_tooltip_label)
    40	            .text_size(px(12.0))
    41	            .line_height(px(18.0))
    42	            .child(self.0.clone())
    43	    }
    44	}
    45	
    46	fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    47	    let text = text.into();
    48	    move |_, cx| cx.new(|_| TextTooltip(text.clone())).into()
    49	}
    50	
    51	/// Session-header label; `row_width` is the enclosing title row (container query).
    52	pub fn header_label(
    53	    preset: Option<&str>,
    54	    roster: &AgentPresetSettingsState,
    55	    row_width: f32,
    56	    copy: &AgentPresetCopy,
    57	    cx: &App,
    58	) -> Option<AnyElement> {
    59	    let (text, title) = model::header_label(preset, &roster.options, copy)?;
    60	    if row_width <= style::label::HIDE_BELOW_ROW {
    61	        return None;
    62	    }
    63	    let p = cx.theme().palette;
    64	    Some(
    65	        div()
    66	            .id("agent-preset-label")
    67	            .flex()
    68	            .items_center()
    69	            .gap(px(style::label::GAP))
    70	            .max_w(px(style::label::MAX_WIDTH))
    71	            .h(px(style::label::HEIGHT))
    72	            .pr(px(2.0))
    73	            .rounded(px(radius::XS))
    74	            .bg(p.alias_interactive_bg_hover)
    75	            .text_size(px(style::label::FONT))
    76	            .line_height(px(style::label::HEIGHT))
    77	            .text_color(p.alias_label_tertiary)
    78	            .overflow_hidden()
    79	            .whitespace_nowrap()
    80	            .text_ellipsis()
    81	            .tooltip(tooltip(title))
    82	            .child(
    83	                icon("agent-preset-outline")
    84	                    .size(style::label::ICON)
    85	                    .color(p.alias_label_tertiary),
    86	            )
    87	            .child(text)
    88	            .into_any_element(),
    89	    )
    90	}
    91	
    92	/// `plugins.add.actions` item: closes the menu (`on_dismiss`) before entering Creator.
    93	pub fn create_plugin_menu_item(
    94	    roster: &AgentPresetSettingsState,
    95	    copy: &AgentPresetCopy,
    96	    on_dismiss: Action,
    97	    start_creator_draft: Action,
    98	    cx: &App,
    99	) -> AnyElement {
   100	    let (enabled, description) = create_plugin_item(roster, copy);
   101	    let p = cx.theme().palette;
   102	    let item = div()
   103	        .id("create-plugin")
   104	        .flex()
   105	        .items_start()
   106	        .gap(px(8.0))
   107	        .px(px(8.0))
   108	        .py(px(6.0))
   109	        .rounded(px(radius::SM))
   110	        .text_size(px(14.0))
   111	        .line_height(px(22.0))
   112	        .text_color(if enabled {
   113	            p.alias_label_primary
   114	        } else {
   115	            p.alias_label_tertiary
   116	        })
   117	        .child(
   118	            icon("agent-preset-outline")
   119	                .size(14.0)
   120	                .color(p.alias_menu_icon),
   121	        )
   122	        .child(
   123	            div()
   124	                .flex()
   125	                .flex_col()
   126	                .gap(px(2.0))
   127	                .min_w_0()
   128	                .child(copy.t("createPlugin"))
   129	                .child(
   130	                    div()
   131	                        .id("create-plugin-description")
   132	                        .max_h(px(36.0))
   133	                        .line_clamp(2)
   134	                        .overflow_hidden()
   135	                        .text_size(px(12.0))
   136	                        .line_height(px(18.0))
   137	                        .text_color(p.alias_label_secondary)
   138	                        .tooltip(tooltip(description.clone()))
   139	                        .child(description),
   140	                ),
   141	        );
   142	    if !enabled {
   143	        return item.cursor_default().into_any_element();
   144	    }
   145	    item.cursor_pointer()
   146	        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
   147	        .on_click(move |_, window, cx| {
   148	            on_dismiss(window, cx);
   149	            start_creator_draft(window, cx);
   150	        })
   151	        .into_any_element()
   152	}
   153	
   154	/// Inject face of the hero chip (`AgentPresetSeatInjected`).
   155	#[derive(Clone)]
   156	pub struct SeatActions {
   157	    pub load: Action,
   158	    /// Stage one preset; resolves to the refusal reason, surfaced through [`AgentPresetSeatState::error`].
   159	    pub select: IdAction,
   160	    pub dismiss_refusal: Rc<dyn Fn(&SeatError, &mut Window, &mut App)>,
   161	    pub introduced: Action,
   162	}
   163	
   164	/// New-session chip with its menu, introduce cue and refusal Toast.
   165	pub struct AgentPresetSeatView {
   166	    state: AgentPresetSeatState,
   167	    developer_tools: bool,
   168	    /// Whether this seat's session is retained by the main view (or unbound).
   169	    main: bool,
   170	    copy: AgentPresetCopy,
   171	    actions: SeatActions,
   172	    open: bool,
   173	    introducing: Option<u64>,
   174	    toast: Option<(u64, SeatError)>,
   175	    seq: u64,
   176	    reduced_motion: bool,
   177	    focus: FocusHandle,
   178	}
   179	
   180	impl AgentPresetSeatView {
   181	    pub fn new(
   182	        copy: AgentPresetCopy,
   183	        actions: SeatActions,
   184	        window: &mut Window,
   185	        cx: &mut Context<Self>,
   186	    ) -> Self {
   187	        (actions.load)(window, cx);
   188	        Self {
   189	            state: AgentPresetSeatState::default(),
   190	            developer_tools: true,
   191	            main: true,
   192	            copy,
   193	            actions,
   194	            open: false,
   195	            introducing: None,
   196	            toast: None,
   197	            seq: 0,
   198	            reduced_motion: false,
   199	            focus: cx.focus_handle(),
   200	        }
   201	    }
   202	
   203	    /// `prefers-reduced-motion: reduce` skips the introduce run.
   204	    pub fn set_reduced_motion(&mut self, reduced: bool) {
   205	        self.reduced_motion = reduced;
   206	    }
   207	
   208	    pub fn set_main(&mut self, main: bool, cx: &mut Context<Self>) {
   209	        self.main = main;
   210	        cx.notify();
   211	    }
   212	
   213	    /// Publish a new seat snapshot and Coding Tools value, replaying the renderer effects.
   214	    pub fn update(
   215	        &mut self,
   216	        state: AgentPresetSeatState,
   217	        developer_tools: bool,
   218	        window: &mut Window,
   219	        cx: &mut Context<Self>,
   220	    ) {
   221	        let options_before = seat_options(&self.state, self.developer_tools).len();
   222	        if state.error != self.state.error {
   223	            self.toast = match &state.error {
   224	                Some(error @ SeatError::Refused { .. }) => {
   225	                    self.seq += 1;
   226	                    Some((self.seq, error.clone()))
   227	                }
   228	                _ => None,
   229	            };
   230	            if let Some((seq, error)) = self.toast.clone() {
   231	                cx.spawn_in(window, async move |this, cx| {
   232	                    cx.background_executor().timer(intro::REFUSAL_HOLD).await;
   233	                    this.update_in(cx, |this, window, cx| {
   234	                        if this.toast.as_ref().is_some_and(|(s, _)| *s == seq) {
   235	                            this.toast = None;
   236	                            (this.actions.dismiss_refusal)(&error, window, cx);
   237	                            cx.notify();
   238	                        }
   239	                    })
   240	                    .ok();
   241	                })
   242	                .detach();
   243	            }
   244	        }
   245	        let options_after = seat_options(&state, developer_tools).len();
   246	        if developer_tools != self.developer_tools || options_after != options_before {
   247	            self.open = false;
   248	        }
   249	        self.state = state;
   250	        self.developer_tools = developer_tools;
   251	        self.arm_intro(window, cx);
   252	        cx.notify();
   253	    }
   254	
   255	    fn arm_intro(&mut self, window: &mut Window, cx: &mut Context<Self>) {
   256	        if !self.state.introduce || !seat_ready(&self.state) || self.introducing.is_some() {
   257	            return;
   258	        }
   259	        let count = seat_label(&self.state, &self.copy).chars().count();
   260	        if count == 0 || self.reduced_motion {
   261	            (self.actions.introduced)(window, cx);
   262	            return;
   263	        }
   264	        self.seq += 1;
   265	        let run = self.seq;
   266	        self.introducing = Some(run);
   267	        cx.spawn_in(window, async move |this, cx| {
   268	            cx.background_executor().timer(intro::total(count)).await;
   269	            this.update_in(cx, |this, window, cx| {
   270	                if this.introducing == Some(run) {
   271	                    this.introducing = None;
   272	                    (this.actions.introduced)(window, cx);
   273	                    cx.notify();
   274	                }
   275	            })
   276	            .ok();
   277	        })
   278	        .detach();
   279	    }
   280	
   281	    fn label_element(&self, label: String) -> AnyElement {
   282	        let Some(run) = self.introducing else {
   283	            return div()
   284	                .min_w_0()
   285	                .overflow_hidden()
   286	                .whitespace_nowrap()
   287	                .text_ellipsis()
   288	                .child(label)
   289	                .into_any_element();
   290	        };
   291	        let chars: Vec<char> = label.chars().collect();
   292	        let count = chars.len();
   293	        div()
   294	            .flex()
   295	            .min_w_0()
   296	            .overflow_hidden()
   297	            .children(
   298	                chars
   299	                    .into_iter()
   300	                    .enumerate()
   301	                    .map(move |(index, character)| {
   302	                        let delay = intro::char_delay_ms(index, count);
   303	                        let total = delay + intro::CHAR_FADE_MS as f32;
   304	                        div()
   305	                            .relative()
   306	                            .whitespace_nowrap()
   307	                            .child(character.to_string())
   308	                            .with_animation(
   309	                                ("seat-char", run as usize * 4096 + index),
   310	                                Animation::new(Duration::from_secs_f32(total / 1000.0)),
   311	                                move |el, t| {
   312	                                    let local = ((t * total - delay) / intro::CHAR_FADE_MS as f32)
   313	                                        .clamp(0.0, 1.0);
   314	                                    // `ease-out`.
   315	                                    let eased = motion::cubic_bezier((0.0, 0.0, 0.58, 1.0), local);
   316	                                    el.opacity(eased)
   317	                                        .top(px(intro::CHAR_RISE_PX * (1.0 - eased)))
   318	                                },
   319	                            )
   320	                    }),
   321	            )
   322	            .into_any_element()
   323	    }
   324	}
   325	
   326	impl Focusable for AgentPresetSeatView {
   327	    fn focus_handle(&self, _: &App) -> FocusHandle {
   328	        self.focus.clone()
   329	    }
   330	}
   331	
   332	impl Render for AgentPresetSeatView {
   333	    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
   334	        let p = cx.theme().palette;
   335	        let mut root = div().relative().flex().flex_col();
   336	        if let Some((_, SeatError::Refused { preset, reason })) = &self.toast {
   337	            let name = preset_display_text(
   338	                &preset.id,
   339	                preset.name.as_deref(),
   340	                preset.description.as_deref(),
   341	                &self.copy,
   342	            )
   343	            .name;
   344	            root = root.child(
   345	                div()
   346	                    .absolute()
   347	                    .bottom(relative(1.0))
   348	                    .flex()
   349	                    .items_center()
   350	                    .gap(px(8.0))
   351	                    .px(px(16.0))
   352	                    .py(px(10.0))
   353	                    .rounded(px(radius::MD))
   354	                    .bg(p.alias_toast_bg)
   355	                    .text_color(p.alias_toast_label)
   356	                    .text_size(px(14.0))
   357	                    .child(
   358	                        icon("warning-outline")
   359	                            .size(16.0)
   360	                            .color(p.alias_toast_label),
   361	                    )
   362	                    .child(
   363	                        self.copy
   364	                            .t_with("switchRefused", &[("name", &name), ("reason", reason)]),
   365	                    ),
   366	            );
   367	        }
   368	        if !self.main || !seat_ready(&self.state) {
   369	            return root;
   370	        }
   371	        let options = seat_options(&self.state, self.developer_tools);
   372	        let expanded = self.open && !options.is_empty();
   373	        let disabled = self.state.busy || options.is_empty();
   374	        let label = seat_label(&self.state, &self.copy);
   375	        let mut glyph = div().flex_none().child(
   376	            icon("agent-preset-outline")
   377	                .size(style::seat::ICON)
   378	                .color(p.alias_label_primary),
   379	        );
   380	        if let Some(run) = self.introducing {
   381	            let glyph_box = glyph;
   382	            glyph = div().child(
   383	                glyph_box.with_animation(
   384	                    ("seat-icon", run as usize),
   385	                    Animation::new(Duration::from_millis(intro::TEXT_DELAY_MS))
   386	                        .with_easing(|t| motion::cubic_bezier(intro::ICON_EASE, t)),
   387	                    |el, t| el.opacity(t),
   388	                ),
   389	            );
   390	        }
   391	        let chip = div()
   392	            .id("agent-preset-seat")
   393	            .track_focus(&self.focus)
   394	            .focus_ring(cx)
   395	            .flex()
   396	            .items_center()
   397	            .gap(px(style::seat::GAP))
   398	            .min_w(px(style::seat::ANCHOR_MIN))
   399	            .max_w(px(style::seat::MAX_WIDTH))
   400	            .min_h(px(style::seat::MIN_HEIGHT))
   401	            .px(px(style::seat::PAD_X))
   402	            .rounded(px(radius::SM))
   403	            .text_size(px(style::seat::FONT))
   404	            .line_height(px(style::seat::LINE))
   405	            .font_weight(gpui::FontWeight::MEDIUM)
   406	            .whitespace_nowrap()
   407	            .text_color(if disabled {
   408	                p.alias_label_dimmed
   409	            } else {
   410	                p.alias_label_primary
   411	            })
   412	            .when(expanded, |el| el.bg(p.alias_interactive_bg_hover))
   413	            .tooltip(tooltip(seat_title(&self.state, &self.copy)))
   414	            .child(glyph)
   415	            .child(self.label_element(label))
   416	            .child(
   417	                icon("chevron-down-outline")
   418	                    .size(style::seat::CHEVRON)
   419	                    .color(p.alias_label_caption),
   420	            );
   421	        let chip = if disabled {
   422	            chip.cursor_default()
   423	        } else {
   424	            chip.cursor_pointer()
   425	                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
   426	                .on_click(cx.listener(|this, _, _, cx| {
   427	                    this.open = !this.open;
   428	                    cx.notify();
   429	                }))
   430	        };
   431	        root = root.child(chip);
   432	        if expanded {
   433	            let current = self.state.current.clone();
   434	            let menu =
   435	                div()
   436	                    .id("agent-preset-menu")
   437	                    .absolute()
   438	                    .top(relative(1.0))
   439	                    .left_0()
   440	                    .mt(px(4.0))
   441	                    .p(px(4.0))
   442	                    .flex()
   443	                    .flex_col()
   444	                    .rounded(px(radius::MD))
   445	                    .bg(p.alias_bg_layer_3)
   446	                    .shadow(cx.theme().elevation_panel(p.alias_border_l2))
   447	                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
   448	                        this.open = false;
   449	                        cx.notify();
   450	                    }))
   451	                    .children(options.into_iter().map(|option| {
   452	                        let text = preset_display_text(
   453	                            &option.id,
   454	                            option.name.as_deref(),
   455	                            option.description.as_deref(),
   456	                            &self.copy,
   457	                        );
   458	                        let selected = option.id == current;
   459	                        let id = option.id.clone();
   460	                        div()
   461	                            .id(SharedString::from(format!("preset-{}", option.id)))
   462	                            .flex()
   463	                            .flex_col()
   464	                            .gap(px(2.0))
   465	                            .max_w(px(style::seat::ITEM_MAX))
   466	                            .px(px(8.0))
   467	                            .py(px(6.0))
   468	                            .rounded(px(radius::SM))
   469	                            .cursor_pointer()
   470	                            .when(selected, |el| el.bg(p.alias_interactive_bg_active))
   471	                            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
   472	                            .child(
   473	                                div()
   474	                                    .text_size(px(13.0))
   475	                                    .line_height(px(20.0))
   476	                                    .text_color(p.alias_label_primary)
   477	                                    .child(text.name),
   478	                            )
   479	                            .child(
   480	                                div()
   481	                                    .text_size(px(style::seat::ITEM_DESC_FONT))
   482	                                    .line_height(px(style::seat::ITEM_DESC_LINE))
   483	                                    .text_color(p.alias_label_caption)
   484	                                    .whitespace_normal()
   485	                                    .child(text.description.unwrap_or_else(|| {
   486	                                        self.copy.t("noDescription").to_string()
   487	                                    })),
   488	                            )
   489	                            .on_click(cx.listener(move |this, _, window, cx| {
   490	                                this.open = false;
   491	                                (this.actions.select)(&id, window, cx);
   492	                                cx.notify();
   493	                            }))
   494	                    }));
   495	            root = root.child(gpui::deferred(menu));
   496	        }
   497	        root.on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
   498	            if this.open && event.keystroke.key == "escape" {
   499	                this.open = false;
   500	                cx.notify();
   501	            }
   502	        }))
   503	    }
   504	}
   505	
   506	/// Inject face of the settings section (`AgentPresetSectionInjected`).
   507	#[derive(Clone)]
   508	pub struct SectionActions {
   509	    pub load: Action,
   510	    pub view: IdAction,
   511	    pub close_view: Action,
   512	    pub make_default: IdAction,
   513	    /// Absent without a conversation flow.
   514	    pub start_creator_draft: Option<Action>,
   515	    /// The settings shell's `close`.
   516	    pub close_settings: Action,
   517	}
   518	
   519	/// Settings › Agent presets.
   520	pub struct AgentPresetSectionView {
   521	    state: AgentPresetSectionState,
   522	    developer_tools: bool,
   523	    /// `(pointer: coarse)` removes the four-line clamp.
   524	    coarse_pointer: bool,
   525	    copy: AgentPresetCopy,
   526	    actions: SectionActions,
   527	    width: f32,
   528	    guide: Option<(PresetGuide, Entity<PresetGuideDialog>)>,
   529	    view_trigger: Option<FocusHandle>,
   530	    card_focus: Vec<(String, FocusHandle, FocusHandle)>,
   531	    viewer_focus: FocusHandle,
   532	    viewer_scroll: ScrollHandle,
   533	    keepalive: Vec<Box<dyn std::any::Any>>,
   534	}
   535	
   536	impl AgentPresetSectionView {
   537	    pub fn new(
   538	        copy: AgentPresetCopy,
   539	        actions: SectionActions,
   540	        window: &mut Window,
   541	        cx: &mut Context<Self>,
   542	    ) -> Self {
   543	        (actions.load)(window, cx);
   544	        Self {
   545	            state: AgentPresetSectionState::default(),
   546	            developer_tools: true,
   547	            coarse_pointer: false,
   548	            copy,
   549	            actions,
   550	            width: style::section::MAX_WIDTH,
   551	            guide: None,
   552	            view_trigger: None,
   553	            card_focus: Vec::new(),
   554	            viewer_focus: cx.focus_handle(),
   555	            viewer_scroll: ScrollHandle::new(),
   556	            keepalive: Vec::new(),
   557	        }
   558	    }
   559	
   560	    pub fn update(
   561	        &mut self,
   562	        state: AgentPresetSectionState,
   563	        developer_tools: bool,
   564	        window: &mut Window,
   565	        cx: &mut Context<Self>,
   566	    ) {
   567	        let opened = self.state.view.is_none() && state.view.is_some();
   568	        // Focus handles belong to live roster cards. Custom presets may be
   569	        // renamed or removed across reloads; retaining their handles would
   570	        // grow this view without bound even though the live roster is bounded.
   571	        self.card_focus
   572	            .retain(|(id, _, _)| state.rows.iter().any(|row| &row.id == id));
   573	        self.state = state;
   574	        self.developer_tools = developer_tools;
   575	        if opened {
   576	            window.focus(&self.viewer_focus);
   577	        }
   578	        cx.notify();
   579	    }
   580	
   581	    /// Retain integration subscriptions/tasks for this view's lifetime.
   582	    pub fn hold(&mut self, value: Box<dyn std::any::Any>) {
   583	        self.keepalive.push(value);
   584	    }
   585	
   586	    pub fn set_width(&mut self, width: f32, coarse_pointer: bool, cx: &mut Context<Self>) {
   587	        self.width = width.min(style::section::MAX_WIDTH);
   588	        self.coarse_pointer = coarse_pointer;
   589	        cx.notify();
   590	    }
   591	
   592	    /// Leaving Settings clears the viewer (the unmount effect).
   593	    pub fn unmount(&mut self, window: &mut Window, cx: &mut App) {
   594	        (self.actions.close_view)(window, cx);
   595	    }
   596	
   597	    fn close_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
   598	        (self.actions.close_view)(window, cx);
   599	        if let Some(trigger) = &self.view_trigger {
   600	            window.focus(trigger);
   601	        }
   602	        cx.notify();
   603	    }
   604	
   605	    fn handles(&mut self, id: &str, cx: &mut Context<Self>) -> (FocusHandle, FocusHandle) {
   606	        if let Some((_, a, b)) = self.card_focus.iter().find(|(i, _, _)| i == id) {
   607	            return (a.clone(), b.clone());
   608	        }
   609	        let pair = (cx.focus_handle(), cx.focus_handle());
   610	        self.card_focus
   611	            .push((id.to_string(), pair.0.clone(), pair.1.clone()));
   612	        pair
   613	    }
   614	
   615	    fn card(&mut self, row: &AgentPresetRow, built_in: bool, cx: &mut Context<Self>) -> AnyElement {
   616	        let p = cx.theme().palette;
   617	        let code_family = cx.theme().typography.code_family.clone();
   618	        let copy = self.copy;
   619	        let display = preset_display_text(
   620	            &row.id,
   621	            row.name.as_deref(),
   622	            row.description.as_deref(),
   623	            &copy,
   624	        );
   625	        let action = selection_action(row, &copy);
   626	        let disabled = card_disabled(row, self.state.saving);
   627	        let (body_focus, view_focus) = self.handles(&row.id, cx);
   628	        let description = display
   629	            .description
   630	            .clone()
   631	            .unwrap_or_else(|| copy.t("noDescription").to_string());
   632	        let group_tag = copy.t(if row.is_default {
   633	            "inUse"
   634	        } else if built_in {
   635	            "builtInGroup"
   636	        } else {
   637	            "customGroup"
   638	        });
   639	        let tag = div()
   640	            .flex_none()
   641	            .px(px(6.0))
   642	            .rounded(px(radius::XS))
   643	            .text_size(px(11.0))
   644	            .line_height(px(18.0))
   645	            .map(|el| {
   646	                if row.is_default {
   647	                    el.bg(p.alias_label_primary).text_color(p.alias_bg_layer_3)
   648	                } else {
   649	                    el.border(px(0.5))
   650	                        .border_color(p.alias_border_l3)
   651	                        .text_color(p.alias_label_tertiary)
   652	                }
   653	            })
   654	            .child(group_tag);
   655	        let broken_badge = row.broken.clone().map(|reason| {
   656	            div()
   657	                .id(SharedString::from(format!("broken-{}", row.id)))
   658	                .flex_none()
   659	                .px(px(8.0))
   660	                .py(px(1.0))
   661	                .rounded(px(radius::PILL))
   662	                .text_size(px(11.0))
   663	                .line_height(px(17.0))
   664	                .font_weight(gpui::FontWeight::MEDIUM)
   665	                .bg(p.alias_state_error_primary)
   666	                .text_color(p.alias_bg_layer_3)
   667	                .tooltip(tooltip(reason))
   668	                .child(copy.t("brokenBadge"))
   669	        });
   670	        let desc = div()
   671	            .id(SharedString::from(format!("desc-{}", row.id)))
   672	            .text_size(px(style::section::DESC_FONT))
   673	            .line_height(px(style::section::DESC_LINE))
   674	            .text_color(p.alias_label_secondary)
   675	            .when(!self.coarse_pointer, |el| {
   676	                el.line_clamp(style::section::DESC_LINES)
   677	                    .max_h(px(
   678	                        style::section::DESC_LINE * style::section::DESC_LINES as f32
   679	                    ))
   680	                    .overflow_hidden()
   681	                    .tooltip(tooltip(description.clone()))
   682	            })
   683	            .child(description);
   684	        let id = row.id.clone();
   685	        let broken = row.broken.is_some();
   686	        let body = div()
   687	            .id(SharedString::from(format!("card-{}", row.id)))
   688	            .track_focus(&body_focus)
   689	            .focus_ring_inset(cx)
   690	            .flex_1()
   691	            .flex()
   692	            .flex_col()
   693	            .gap(px(12.0))
   694	            .pt(px(style::section::CARD_PAD.0))
   695	            .px(px(style::section::CARD_PAD.1))
   696	            .pb(px(style::section::CARD_PAD.2))
   697	            .rounded_t(px(radius::XL))
   698	            .tooltip(tooltip(action))
   699	            .when(disabled || broken, |el| el.cursor_default())
   700	            .when(!disabled && !broken, |el| el.cursor_pointer())
   701	            .when(!disabled, |el| {
   702	                let make_default = self.actions.make_default.clone();
   703	                el.on_click(move |_, window, cx| {
   704	                    if !broken {
   705	                        make_default(&id, window, cx);
   706	                    }
   707	                })
   708	            })
   709	            .child(
   710	                div()
   711	                    .flex()
   712	                    .items_start()
   713	                    .gap(px(12.0))
   714	                    .child(
   715	                        div()
   716	                            .flex_1()
   717	                            .min_w_0()
   718	                            .flex()
   719	                            .items_center()
   720	                            .gap(px(6.0))
   721	                            .child(
   722	                                div()
   723	                                    .min_w_0()
   724	                                    .text_size(px(style::section::NAME_FONT))
   725	                                    .line_height(px(style::section::NAME_LINE))
   726	                                    .font_weight(gpui::FontWeight::SEMIBOLD)
   727	                                    .overflow_hidden()
   728	                                    .whitespace_nowrap()
   729	                                    .text_ellipsis()
   730	                                    .child(display.name.clone()),
   731	                            )
   732	                            .children(broken_badge)
   733	                            .child(tag),
   734	                    )
   735	                    .child(
   736	                        div()
   737	                            .flex_shrink_0()
   738	                            .max_w(relative(0.35))
   739	                            .font_family(code_family.clone())
   740	                            .text_size(px(style::section::ID_FONT))
   741	                            .line_height(px(style::section::ID_LINE))
   742	                            .text_color(p.alias_label_tertiary)
   743	                            .overflow_hidden()
   744	                            .whitespace_nowrap()
   745	                            .text_ellipsis()
   746	                            .child(row.id.clone()),
   747	                    ),
   748	            )
   749	            .child(desc)
   750	            .when(self.coarse_pointer, |el| {
   751	                el.children(row.broken.clone().map(|reason| {
   752	                    div()
   753	                        .text_size(px(12.0))
   754	                        .text_color(p.alias_state_error_primary)
   755	                        .child(reason)
   756	                }))
   757	            });
   758	        let help = preset_guide(&row.id, if built_in { "system" } else { "user" });
   759	        let help_button = |label: SharedString,
   760	                           page: PresetGuidePage,
   761	                           guide: PresetGuide,
   762	                           id: String,
   763	                           cx: &mut Context<Self>| {
   764	            div()
   765	                .id(SharedString::from(format!("{id}-{page:?}")))
   766	                .px(px(6.0))
   767	                .py(px(5.0))
   768	                .min_h(px(28.0))
   769	                .rounded(px(radius::SM))
   770	                .text_size(px(12.0))
   771	                .text_color(p.alias_label_tertiary)
   772	                .cursor_pointer()
   773	                .hover(move |s| {
   774	                    s.text_color(p.alias_label_primary)
   775	                        .bg(p.alias_interactive_bg_hover)
   776	                })
   777	                .child(label)
   778	                .on_click(cx.listener(move |this, _, window, cx| {
   779	                    let copy = this.copy;
   780	                    let dialog = cx.new(|cx| PresetGuideDialog::new(guide, page, copy, window, cx));
   781	                    cx.subscribe(&dialog, |this, _, _: &GuideClosed, cx| {
   782	                        this.guide = None;
   783	                        cx.notify();
   784	                    })
   785	                    .detach();
   786	                    this.guide = Some((guide, dialog));
   787	                    cx.notify();
   788	                }))
   789	        };
   790	        let foot_help = help.map(|guide| {
   791	            div()
   792	                .flex()
   793	                .items_center()
   794	                .gap(px(4.0))
   795	                .mr_auto()
   796	                .child(help_button(
   797	                    copy.t("modeExplanation"),
   798	                    PresetGuidePage::Explanation,
   799	                    guide,
   800	                    row.id.clone(),
   801	                    cx,
   802	                ))
   803	                .child(help_button(
   804	                    copy.t("howToUse"),
   805	                    PresetGuidePage::Usage,
   806	                    guide,
   807	                    row.id.clone(),
   808	                    cx,
   809	                ))
   810	        });
   811	        let view_id = row.id.clone();
   812	        let view_button = div()
   813	            .id(SharedString::from(format!("view-{}", row.id)))
   814	            .track_focus(&view_focus)
   815	            .focus_ring_inset(cx)
   816	            .p(px(6.0))
   817	            .rounded(px(radius::SM))
   818	            .text_color(p.alias_label_tertiary)
   819	            .cursor_pointer()
   820	            .hover(move |s| s.bg(p.alias_bg_layer_1).text_color(p.alias_label_primary))
   821	            .tooltip(tooltip(copy.t("view")))
   822	            .child(icon("browse-outline").size(16.0))
   823	            .on_click(cx.listener(move |this, _, window, cx| {
   824	                this.view_trigger = Some(view_focus.clone());
   825	                (this.actions.view)(&view_id, window, cx);
   826	            }));
   827	        let border = if row.broken.is_some() {
   828	            p.alias_state_error_primary
   829	        } else if row.is_default {
   830	            p.alias_border_selected
   831	        } else {
   832	            style::settings_card_stroke(&p)
   833	        };
   834	        div()
   835	            .id(SharedString::from(format!("preset-card-{}", row.id)))
   836	            .flex()
   837	            .flex_col()
   838	            .flex_1()
   839	            .min_w(px(style::section::CARD_MIN))
   840	            .border(px(0.5))
   841	            .border_color(border)
   842	            .rounded(px(radius::XL))
   843	            .bg(if row.is_default {
   844	                p.alias_bg_module_platform
   845	            } else {
   846	                style::settings_card_fill(&p)
   847	            })
   848	            .when(!row.is_default, |el| {
   849	                el.hover(move |s| s.bg(p.alias_interactive_bg_hover))
   850	            })
   851	            .child(body)
   852	            .child(
   853	                div()
   854	                    .flex()
   855	                    .flex_wrap()
   856	                    .items_center()
   857	                    .justify_end()
   858	                    .gap(px(2.0))
   859	                    .px(px(10.0))
   860	                    .py(px(6.0))
   861	                    .border_t(px(0.5))
   862	                    .border_color(p.alias_border_l2)
   863	                    .children(foot_help)
   864	                    .child(view_button),
   865	            )
   866	            .into_any_element()
   867	    }
   868	
   869	    fn viewer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
   870	        let view = self.state.view.as_ref()?;
   871	        let p = cx.theme().palette;
   872	        let code_family = cx.theme().typography.code_family.clone();
   873	        let title = viewer_title(&self.state, &self.copy);
   874	        let close = self.copy.t("close");
   875	        let panel = div()
   876	            .id("preset-viewer")
   877	            .track_focus(&self.viewer_focus)
   878	            .w(px(style::section::VIEWER_WIDTH))
   879	            .max_w_full()
   880	            .flex()
   881	            .flex_col()
   882	            .gap(px(16.0))
   883	            .p(px(24.0))
   884	            .rounded(px(radius::PANEL))
   885	            .bg(p.alias_bg_layer_3)
   886	            .shadow(cx.theme().elevation_prominent(p.alias_border_l2))
   887	            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
   888	                if event.keystroke.key == "escape" {
   889	                    cx.stop_propagation();
   890	                    this.close_viewer(window, cx);
   891	                }
   892	            }))
   893	            .child(
   894	                div()
   895	                    .flex()
   896	                    .items_center()
   897	                    .justify_between()
   898	                    .text_size(px(16.0))
   899	                    .font_weight(gpui::FontWeight::MEDIUM)
   900	                    .child(title)
   901	                    .child(
   902	                        div()
   903	                            .id("viewer-close-x")
   904	                            .cursor_pointer()
   905	                            .rounded(px(radius::SM))
   906	                            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
   907	                            .tooltip(tooltip(close.clone()))
   908	                            .child(icon("close-outline").size(18.0))
   909	                            .on_click(
   910	                                cx.listener(|this, _, window, cx| this.close_viewer(window, cx)),
   911	                            ),
   912	                    ),
   913	            )
   914	            .child(
   915	                dsh_ui_prelude::components::scroll_area(
   916	                    "viewer-code",
   917	                    &self.viewer_scroll,
   918	                    Elevation::L2,
   919	                    div()
   920	                        .p(px(12.0))
   921	                        .font_family(code_family)
   922	                        .text_size(px(style::section::VIEWER_FONT))
   923	                        .line_height(px(style::section::VIEWER_FONT * 1.5))
   924	                        .text_color(p.alias_label_secondary)
   925	                        .whitespace_nowrap()
   926	                        .children(
   927	                            view.content
   928	                                .replace('\t', "  ")
   929	                                .lines()
   930	                                .map(|l| div().child(l.to_string()))
   931	                                .collect::<Vec<_>>(),
   932	                        ),
   933	                    cx,
   934	                )
   935	                .max_h(px(style::section::VIEWER_MAX_HEIGHT))
   936	                .border(px(0.5))
   937	                .border_color(p.alias_border_l4)
   938	                .rounded(px(radius::LG))
   939	                .bg(p.alias_bg_layer_2),
   940	            )
   941	            .child(
   942	                div().flex().justify_end().child(
   943	                    div()
   944	                        .id("viewer-close")
   945	                        .px(px(16.0))
   946	                        .py(px(6.0))
   947	                        .rounded(px(radius::MD))
   948	                        .border(px(1.0))
   949	                        .border_color(p.alias_border_l3)
   950	                        .cursor_pointer()
   951	                        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
   952	                        .child(close)
   953	                        .on_click(cx.listener(|this, _, window, cx| this.close_viewer(window, cx))),
   954	                ),
   955	            );
   956	        Some(modal_overlay(panel.into_any_element(), cx))
   957	    }
   958	}
   959	
   960	fn modal_overlay(panel: AnyElement, cx: &App) -> AnyElement {
   961	    let p = cx.theme().palette;
   962	    gpui::deferred(
   963	        gpui::anchored().child(
   964	            div()
   965	                .occlude()
   966	                .size_full()
   967	                .flex()
   968	                .items_center()
   969	                .justify_center()
   970	                .bg(p.alias_bg_mask_1)
   971	                .child(panel),
   972	        ),
   973	    )
   974	    .with_priority(2)
   975	    .into_any_element()
   976	}
   977	
   978	impl Render for AgentPresetSectionView {
   979	    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
   980	        let p = cx.theme().palette;
   981	        let has_flow = self.actions.start_creator_draft.is_some();
   982	        let creator = creator_available(&self.state, has_flow);
   983	        let groups = section_groups(&self.state, self.developer_tools, creator);
   984	        let columns = style::section::columns(self.width);
   985	        let mut sections = Vec::new();
   986	        for (index, group) in groups.into_iter().enumerate() {
   987	            let cards: Vec<AnyElement> = group
   988	                .rows
   989	                .iter()
   990	                .map(|row| self.card(row, group.built_in, cx))
   991	                .collect();
   992	            let mut grid = div().flex().flex_col().gap(px(style::section::CARD_GAP));
   993	            let mut cards = cards.into_iter().peekable();
   994	            while cards.peek().is_some() {
   995	                let mut line = div().flex().gap(px(style::section::CARD_GAP));
   996	                for _ in 0..columns {
   997	                    line = line.child(cards.next().unwrap_or_else(|| {
   998	                        div()
   999	                            .flex_1()
  1000	                            .min_w(px(style::section::CARD_MIN))
  1001	                            .into_any_element()
  1002	                    }));
  1003	                }
  1004	                grid = grid.child(line);
  1005	            }
  1006	            let entry = group.creator_entry.then(|| {
  1007	                let saving = self.state.saving;
  1008	                div()
  1009	                    .id("creator-draft")
  1010	                    .flex()
  1011	                    .items_center()
  1012	                    .justify_center()
  1013	                    .gap(px(6.0))
  1014	                    .h(px(style::section::CREATOR_HEIGHT))
  1015	                    .border(px(1.0))
  1016	                    .border_dashed()
  1017	                    .border_color(p.alias_border_l3)
  1018	                    .rounded(px(radius::LG))
  1019	                    .text_size(px(14.0))
  1020	                    .line_height(px(22.0))
  1021	                    .text_color(p.alias_label_primary)
  1022	                    .when(saving, |el| el.opacity(0.4).cursor_default())
  1023	                    .when(!saving, |el| {
  1024	                        el.cursor_pointer()
  1025	                            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
  1026	                            .on_click(cx.listener(|this, _, window, cx| {
  1027	                                if let Some(start) = this.actions.start_creator_draft.clone() {
  1028	                                    start(window, cx);
  1029	                                    (this.actions.close_settings)(window, cx);
  1030	                                }
  1031	                            }))
  1032	                    })
  1033	                    .child(icon("plus-outline").size(14.0).color(p.alias_label_primary))
  1034	                    .child(self.copy.t("creatorDraft"))
  1035	            });
  1036	            sections.push(
  1037	                div()
  1038	                    .flex()
  1039	                    .flex_col()
  1040	                    .gap(px(style::section::GROUP_GAP))
  1041	                    .when(index > 0, |el| el.mt(px(style::section::GROUP_EXTRA)))
  1042	                    .child(
  1043	                        div()
  1044	                            .text_size(px(12.0))
  1045	                            .font_weight(gpui::FontWeight::MEDIUM)
  1046	                            .text_color(p.alias_label_tertiary)
  1047	                            .child(self.copy.t(if group.built_in {
  1048	                                "builtInGroup"
  1049	                            } else {
  1050	                                "customGroup"
  1051	                            })),
  1052	                    )
  1053	                    .when(!group.rows.is_empty(), |el| el.child(grid))
  1054	                    .children(entry),
  1055	            );
  1056	        }
  1057	        let _ = window;
  1058	        div()
  1059	            .flex()
  1060	            .flex_col()
  1061	            .gap(px(style::section::GAP))
  1062	            .max_w(px(style::section::MAX_WIDTH))
  1063	            .text_color(p.alias_label_primary)
  1064	            .child(
  1065	                div()
  1066	                    .flex()
  1067	                    .flex_col()
  1068	                    .gap(px(4.0))
  1069	                    .child(
  1070	                        div()
  1071	                            .text_size(px(16.0))
  1072	                            .line_height(px(24.0))
  1073	                            .font_weight(gpui::FontWeight::MEDIUM)
  1074	                            .child(self.copy.t("nav")),
  1075	                    )
  1076	                    .child(
  1077	                        div()
  1078	                            .text_size(px(14.0))
  1079	                            .line_height(px(22.0))
  1080	                            .text_color(p.alias_label_tertiary)
  1081	                            .child(self.copy.t("sectionIntro")),
  1082	                    ),
  1083	            )
  1084	            .children(self.state.error.clone().map(|e| {
  1085	                div()
  1086	                    .text_size(px(12.0))
  1087	                    .text_color(p.alias_state_error_primary)
  1088	                    .child(e)
  1089	            }))
  1090	            .children(sections)
  1091	            .children(
  1092	                self.guide
  1093	                    .as_ref()
  1094	                    .map(|(_, dialog)| modal_overlay(dialog.clone().into_any_element(), cx)),
  1095	            )
  1096	            .children(self.viewer(cx))
  1097	    }
  1098	}
  1099	
  1100	/// Emitted when the guide closes (Escape, ×); the section drops the dialog.
  1101	pub struct GuideClosed;
  1102	
  1103	/// Read-only mode help with two tabs; each page keeps its own scroll position.
  1104	pub struct PresetGuideDialog {
  1105	    guide: PresetGuide,
  1106	    page: PresetGuidePage,
  1107	    copy: AgentPresetCopy,
  1108	    scroll: [ScrollHandle; 2],
  1109	    /// Close ×, explanation tab, usage tab, active panel: the Tab-trap order.
  1110	    focus: [FocusHandle; 4],
  1111	}
  1112	
  1113	impl gpui::EventEmitter<GuideClosed> for PresetGuideDialog {}
  1114	
  1115	impl PresetGuideDialog {
  1116	    pub fn new(
  1117	        guide: PresetGuide,
  1118	        page: PresetGuidePage,
  1119	        copy: AgentPresetCopy,
  1120	        window: &mut Window,
  1121	        cx: &mut Context<Self>,
  1122	    ) -> Self {
  1123	        let focus = [
  1124	            cx.focus_handle(),
  1125	            cx.focus_handle(),
  1126	            cx.focus_handle(),
  1127	            cx.focus_handle(),
  1128	        ];
  1129	        // The selected tab takes focus on open.
  1130	        window.focus(
  1131	            &focus[if page == PresetGuidePage::Explanation {
  1132	                1
  1133	            } else {
  1134	                2
  1135	            }],
  1136	        );
  1137	        Self {
  1138	            guide,
  1139	            page,
  1140	            copy,
  1141	            scroll: [ScrollHandle::new(), ScrollHandle::new()],
  1142	            focus,
  1143	        }
  1144	    }
  1145	
  1146	    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
  1147	        match event.keystroke.key.as_str() {
  1148	            "escape" => {
  1149	                cx.stop_propagation();
  1150	                cx.emit(GuideClosed);
  1151	            }
  1152	            "tab" => {
  1153	                let focused = self.focus.iter().position(|f| f.is_focused(window));
  1154	                if let Some(next) =
  1155	                    trap_tab(focused, self.focus.len(), event.keystroke.modifiers.shift)
  1156	                {
  1157	                    cx.stop_propagation();
  1158	                    window.focus(&self.focus[next]);
  1159	                } else if let Some(i) = focused {
  1160	                    cx.stop_propagation();
  1161	                    let next = if event.keystroke.modifiers.shift {
  1162	                        i - 1
  1163	                    } else {
  1164	                        i + 1
  1165	                    };
  1166	                    window.focus(&self.focus[next]);
  1167	                }
  1168	            }
  1169	            "left" | "right"
  1170	                if self.focus[1].is_focused(window) || self.focus[2].is_focused(window) =>
  1171	            {
  1172	                self.page = if self.page == PresetGuidePage::Explanation {
  1173	                    PresetGuidePage::Usage
  1174	                } else {
  1175	                    PresetGuidePage::Explanation
  1176	                };
  1177	                window.focus(
  1178	                    &self.focus[if self.page == PresetGuidePage::Explanation {
  1179	                        1
  1180	                    } else {
  1181	                        2
  1182	                    }],
  1183	                );
  1184	                cx.notify();
  1185	            }
  1186	            _ => {}
  1187	        }
  1188	    }
  1189	
  1190	    fn markdown(&self, text: &str, cx: &App) -> AnyElement {
  1191	        let p = cx.theme().palette;
  1192	        let mut column = div().flex().flex_col();
  1193	        for block in dsh_ui_prelude::markdown::parse(text) {
  1194	            let source = text.get(block.source.clone()).unwrap_or("").trim();
  1195	            let quote = source.starts_with('>');
  1196	            let heading = source.starts_with("### ");
  1197	            let body = source
  1198	                .trim_start_matches("### ")
  1199	                .lines()
  1200	                .map(|l| l.trim_start_matches('>').trim_start())
  1201	                .collect::<Vec<_>>()
  1202	                .join("\n");
  1203	            column = column.child(if heading {
  1204	                div()
  1205	                    .mt(px(28.0))
  1206	                    .mb(px(10.0))
  1207	                    .text_size(px(16.0))
  1208	                    .line_height(px(24.0))
  1209	                    .font_weight(gpui::FontWeight::SEMIBOLD)
  1210	                    .child(body)
  1211	            } else if quote {
  1212	                div()
  1213	                    .my(px(10.0))
  1214	                    .px(px(16.0))
  1215	                    .py(px(14.0))
  1216	                    .rounded(px(radius::LG))
  1217	                    .bg(p.alias_bg_module_platform)
  1218	                    .text_size(px(16.0))
  1219	                    .line_height(px(26.0))
  1220	                    .child(body)
  1221	            } else {
  1222	                div()
  1223	                    .mb(px(16.0))
  1224	                    .text_size(px(16.0))
  1225	                    .line_height(px(16.0 * 1.625))
  1226	                    .child(body)
  1227	            });
  1228	        }
  1229	        column.into_any_element()
  1230	    }
  1231	}
  1232	
  1233	impl Focusable for PresetGuideDialog {
  1234	    fn focus_handle(&self, _: &App) -> FocusHandle {
  1235	        self.focus[3].clone()
  1236	    }
  1237	}
  1238	
  1239	impl Render for PresetGuideDialog {
  1240	    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
  1241	        let p = cx.theme().palette;
  1242	        let copy = self.copy;
  1243	        let tab = |label: SharedString,
  1244	                   page: PresetGuidePage,
  1245	                   focus: &FocusHandle,
  1246	                   current: PresetGuidePage,
  1247	                   cx: &mut Context<Self>| {
  1248	            let selected = page == current;
  1249	            div()
  1250	                .id(SharedString::from(format!("guide-tab-{page:?}")))
  1251	                .track_focus(focus)
  1252	                .focus_ring_inset(cx)
  1253	                .flex_1()
  1254	                .flex()
  1255	                .justify_center()
  1256	                .py(px(4.0))
  1257	                .rounded(px(radius::SM))
  1258	                .text_size(px(14.0))
  1259	                .cursor_pointer()
  1260	                .when(selected, |el| {
  1261	                    el.bg(p.alias_bg_layer_3).text_color(p.alias_label_primary)
  1262	                })
  1263	                .when(!selected, |el| el.text_color(p.alias_label_secondary))
  1264	                .child(label)
  1265	                .on_click(cx.listener(move |this, _, _, cx| {
  1266	                    this.page = page;
  1267	                    cx.notify();
  1268	                }))
  1269	        };
  1270	        let index = if self.page == PresetGuidePage::Explanation {
  1271	            0
  1272	        } else {
  1273	            1
  1274	        };
  1275	        let panel_content =
  1276	            match self.page {
  1277	                PresetGuidePage::Explanation => self.markdown(&copy.t(self.guide.explanation), cx),
  1278	                PresetGuidePage::Usage => div()
  1279	                    .flex()
  1280	                    .flex_col()
  1281	                    .gap(px(style::guide::EXAMPLE_GAP))
  1282	                    .children(guide_examples(&copy.t(self.guide.usage)).into_iter().map(
  1283	                        |example| {
  1284	                            div()
  1285	                                .flex()
  1286	                                .flex_col()
  1287	                                .child(
  1288	                                    div()
  1289	                                        .flex()
  1290	                                        .flex_wrap()
  1291	                                        .items_center()
  1292	                                        .gap(px(10.0))
  1293	                                        .mb(px(8.0))
  1294	                                        .child(
  1295	                                            div()
  1296	                                                .text_size(px(16.0))
  1297	                                                .line_height(px(24.0))
  1298	                                                .font_weight(gpui::FontWeight::SEMIBOLD)
  1299	                                                .child(example.title),
  1300	                                        )
  1301	                                        .child(
  1302	                                            div()
  1303	                                                .flex()
  1304	                                                .items_center()
  1305	                                                .gap(px(4.0))
  1306	                                                .px(px(6.0))
  1307	                                                .rounded(px(radius::XS))
  1308	                                                .bg(p.alias_interactive_bg_hover)
  1309	                                                .text_size(px(12.0))
  1310	                                                .text_color(p.alias_label_secondary)
  1311	                                                .child(icon("list-pen-outline").size(12.0))
  1312	                                                .child(copy.t("guideExampleTask")),
  1313	                                        ),
  1314	                                )
  1315	                                .child(self.markdown(&example.body, cx))
  1316	                        },
  1317	                    ))
  1318	                    .into_any_element(),
  1319	            };
  1320	        let (t, r, b, l) = style::guide::HEADER_PAD;
  1321	        div()
  1322	            .id("preset-guide")
  1323	            .w(px(style::guide::WIDTH))
  1324	            .h(px(style::guide::HEIGHT))
  1325	            .max_w_full()
  1326	            .max_h_full()
  1327	            .flex()
  1328	            .flex_col()
  1329	            .rounded(px(radius::PANEL))
  1330	            .bg(p.alias_bg_layer_3)
  1331	            .text_color(p.alias_label_primary)
  1332	            .shadow(cx.theme().elevation_prominent(p.alias_border_l2))
  1333	            .on_key_down(cx.listener(Self::key_down))
  1334	            .child(
  1335	                div()
  1336	                    .flex_none()
  1337	                    .pt(px(t))
  1338	                    .pr(px(r))
  1339	                    .pb(px(b))
  1340	                    .pl(px(l))
  1341	                    .child(
  1342	                        div()
  1343	                            .flex()
  1344	                            .items_center()
  1345	                            .justify_between()
  1346	                            .gap(px(16.0))
  1347	                            .child(
  1348	                                div()
  1349	                                    .text_size(px(style::guide::TITLE_FONT))
  1350	                                    .line_height(px(style::guide::TITLE_LINE))
  1351	                                    .font_weight(gpui::FontWeight::SEMIBOLD)
  1352	                                    .child(copy.t(self.guide.name)),
  1353	                            )
  1354	                            .child(
  1355	                                div()
  1356	                                    .id("guide-close")
  1357	                                    .track_focus(&self.focus[0])
  1358	                                    .focus_ring_inset(cx)
  1359	                                    .size(px(style::guide::CLOSE))
  1360	                                    .flex()
  1361	                                    .items_center()
  1362	                                    .justify_center()
  1363	                                    .rounded(px(radius::MD))
  1364	                                    .text_color(p.alias_label_tertiary)
  1365	                                    .cursor_pointer()
  1366	                                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
  1367	                                    .tooltip(tooltip(copy.t("close")))
  1368	                                    .child(icon("close-outline").size(18.0))
  1369	                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(GuideClosed))),
  1370	                            ),
  1371	                    )
  1372	                    .child(
  1373	                        div()
  1374	                            .mt(px(8.0))
  1375	                            .text_size(px(14.0))
  1376	                            .line_height(px(22.0))
  1377	                            .text_color(p.alias_label_secondary)
  1378	                            .child(copy.t(self.guide.intro)),
  1379	                    ),
  1380	            )
  1381	            .child(
  1382	                div()
  1383	                    .flex_none()
  1384	                    .mx(px(style::guide::TABS_MARGIN.0))
  1385	                    .mb(px(style::guide::TABS_MARGIN.1))
  1386	                    .flex()
  1387	                    .p(px(2.0))
  1388	                    .rounded(px(radius::MD))
  1389	                    .bg(p.alias_interactive_bg_hover)
  1390	                    .child(tab(
  1391	                        copy.t("modeExplanation"),
  1392	                        PresetGuidePage::Explanation,
  1393	                        &self.focus[1].clone(),
  1394	                        self.page,
  1395	                        cx,
  1396	                    ))
  1397	                    .child(tab(
  1398	                        copy.t("howToUse"),
  1399	                        PresetGuidePage::Usage,
  1400	                        &self.focus[2].clone(),
  1401	                        self.page,
  1402	                        cx,
  1403	                    )),
  1404	            )
  1405	            .child(
  1406	                div()
  1407	                    .id(SharedString::from(format!("guide-panel-{index}")))
  1408	                    .track_focus(&self.focus[3])
  1409	                    .flex_1()
  1410	                    .min_h_0()
  1411	                    .child(dsh_ui_prelude::components::scroll_area(
  1412	                        ("guide-scroll", index),
  1413	                        &self.scroll[index],
  1414	                        Elevation::L2,
  1415	                        div()
  1416	                            .pl(px(28.0))
  1417	                            .pr(px(24.0))
  1418	                            .pb(px(24.0))
  1419	                            .child(panel_content),
  1420	                        cx,
  1421	                    )),
  1422	            )
  1423	    }
  1424	}
