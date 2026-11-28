# V6 baseline mismatch reproduction

Captured before editing in branch vm5-visual6/V6-native-right-panels-advanced at 6934a9d0afe8eb6e07c87ba70f8709463ca88ac4.

## Rust baseline: single visible pane
`rust/apps/dsh-gpui/src/main.rs` renders only `layout.primary.tabs` in the strip and dispatches exactly one active body. Secondary/floating model state exists but has no simultaneous visual pane rendering:
```
  9957	    fn terminal_sidebar(
  9958	        &mut self,
  9959	        width: f32,
  9960	        height: f32,
  9961	        window: &mut Window,
  9962	        cx: &mut Context<Self>,
  9963	    ) -> impl IntoElement {
  9964	        let theme = cx.theme();
  9965	        let p = theme.palette;
  9966	        let title = terminal_copy(cx, "title", &[]);
  9967	        let new_label = terminal_copy(cx, "new", &[]);
  9968	        let active_tab = self.active_right_tab();
  9969	        let active_tab_key = active_tab.as_ref().map(occurrence_key);
  9970	        let active_tab_kind = active_tab.as_ref().map(|tab| tab.id.clone());
  9971	        let body_height = (height - 38.0).max(80.0);
  9972	        let terminal_size = self.theme_snapshot.font_sizes.get(FontRole::Terminal) as f32;
  9973	        let terminal_scale = terminal_size / 13.0;
  9974	        let terminal_cell_width = 7.8 * terminal_scale;
  9975	        let terminal_line_height = 18.0 * terminal_scale;
  9976	        let terminal_family = Self::configured_family(
  9977	            self.theme_snapshot.font_families.get(FontRole::Terminal),
  9978	            "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
  9979	        );
  9980	        let active = self.active_terminal().map(|(key, view)| {
  9981	            let session = self.terminal_sidebar.session_id.clone();
  9982	            let host_state = view.state.get_snapshot();
  9983	            let cache_key = (session.clone(), key.clone());
  9984	            let scroll = self
  9985	                .terminal_scrolls
  9986	                .entry((session, key.clone()))
  9987	                .or_insert_with(ScrollHandle::new)
  9988	                .clone();
  9989	            let scroll_top = -f32::from(scroll.offset().y);
  9990	            let scroll_bottom = f32::from(scroll.max_offset().height);
  9991	            let presentation = self.terminal_presentations.entry(cache_key).or_default();
  9992	            presentation.mount(&view);
  9993	            presentation.observe_scroll(scroll_top, scroll_bottom);
  9994	            presentation.apply_render(view.as_ref(), &host_state);
  9995	            let projected = presentation.view_state(&host_state);
  9996	            if projected.writable
  9997	                && let Some((cols, rows)) = fit_grid(
  9998	                    width - 16.0,
  9999	                    body_height,
 10000	                    terminal_cell_width,
 10001	                    terminal_line_height,
 10002	                    projected.max_cols,
 10003	                    projected.max_rows,
 10004	                )
 10005	                && (projected.cols != cols || projected.rows != rows)
 10006	                && presentation.resize_pending() != Some((cols as usize, rows as usize))
 10007	            {
 10008	                presentation.resize_host(cols as usize, rows as usize);
 10009	                view.resize(cols as usize, rows as usize);
 10010	            }
 10011	            let projected = presentation.view_state(&host_state);
 10012	            let cursor = (
 10013	                projected.styled_screen.cursor_row,
 10014	                projected.styled_screen.cursor_col,
 10015	                projected.styled_screen.cursor_hidden,
 10016	            );
 10017	            let follow = presentation.follows_scroll_bottom();
 10018	            (key, view, projected, cursor, scroll, follow)
 10019	        });
 10020	        if let Some((_, _, _, _, scroll, true)) = active.as_ref() {
 10021	            scroll.scroll_to_bottom();
 10022	        }
 10023
 10024	        let mut strip = div()
 10025	            .flex()
 10026	            .flex_none()
 10027	            .items_center()
 10028	            .h(px(38.0))
 10029	            .pt(px(10.0))
 10030	            .pl(px(10.0))
 10031	            .pr(px(6.0))
 10032	            .gap(px(4.0))
 10033	            .overflow_hidden();
 10034	        for tab in self.terminal_sidebar.layout.primary.tabs.clone() {
 10035	            let key = occurrence_key(&tab);
...
 10276	                    row = row.child(text);
 10277	                }
 10278	                if readonly {
 10279	                    let control_view = view.clone();
 10280	                    row = row.child(terminal_copy(cx, "readonly", &[])).child(
 10281	                        div()
 10282	                            .id("terminal-take-control")
 10283	                            .px(px(8.0))
 10284	                            .h(px(22.0))
 10285	                            .flex()
 10286	                            .items_center()
 10287	                            .rounded(px(5.0))
 10288	                            .cursor_pointer()
 10289	                            .bg(p.alias_button_tool_bar_fill)
 10290	                            .text_color(p.alias_label_primary)
 10291	                            .hover(move |style| style.bg(p.alias_button_tool_bar_hover))
 10292	                            .on_click(cx.listener(move |_, _, _, cx| {
 10293	                                control_view.connect();
 10294	                                cx.notify();
 10295	                            }))
 10296	                            .child(terminal_copy(cx, "control", &[])),
 10297	                    );
 10298	                }
 10299	                if retry {
 10300	                    let reconnect_view = view.clone();
 10301	                    let refresh_view = view.clone();
 10302	                    let runtime = self.runtime_handle.clone();
 10303	                    let has_info = state.process_state.is_some();
 10304	                    row = row.child(
 10305	                        div()
 10306	                            .id("terminal-reconnect")
 10307	                            .px(px(8.0))
 10308	                            .h(px(22.0))
 10309	                            .flex()
 10310	                            .items_center()
 10311	                            .rounded(px(5.0))
 10312	                            .cursor_pointer()
 10313	                            .bg(p.alias_button_tool_bar_fill)
 10314	                            .text_color(p.alias_label_primary)
 10315	                            .hover(move |style| style.bg(p.alias_button_tool_bar_hover))
...
 11017	                        .items_center()
 11018	                        .rounded(px(4.0))
 11019	                        .cursor_pointer()
 11020	                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 11021	                        .on_click(cx.listener(move |this, _, _, cx| {
 11022	                            this.right_tab_menu = None;
 11023	                            this.close_terminal_tab(&close_target);
 11024	                            cx.notify();
 11025	                        }))
 11026	                        .child(sidebar_copy(cx, "menu.close", &[])),
 11027	                )
 11028	                .child(
 11029	                    div()
 11030	                        .id("right-tab-menu-close-others")
 11031	                        .h(px(28.0))
 11032	                        .px(px(8.0))
 11033	                        .flex()
 11034	                        .items_center()
 11035	                        .rounded(px(4.0))
 11036	                        .cursor_pointer()
 11037	                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 11038	                        .on_click(cx.listener(move |this, _, _, cx| {
 11039	                            this.right_tab_menu = None;
 11040	                            for key in other_keys.clone() {
 11041	                                this.close_terminal_tab(&key);
 11042	                            }
 11043	                            cx.notify();
 11044	                        }))
 11045	                        .child(sidebar_copy(cx, "menu.closeOthers", &[])),
 11046	                );
 11047	            if !right_keys.is_empty() {
 11048	                menu = menu.child(
 11049	                    div()
 11050	                        .id("right-tab-menu-close-right")
 11051	                        .h(px(28.0))
 11052	                        .px(px(8.0))
 11053	                        .flex()
 11054	                        .items_center()
 11055	                        .rounded(px(4.0))
 11056	                        .cursor_pointer()
 11057	                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
 11058	                        .on_click(cx.listener(move |this, _, _, cx| {
 11059	                            this.right_tab_menu = None;
 11060	                            for key in right_keys.clone() {
 11061	                                this.close_terminal_tab(&key);
 11062	                            }
 11063	                            cx.notify();
 11064	                        }))
 11065	                        .child(sidebar_copy(cx, "menu.closeRight", &[])),
 11066	                );
 11067	            }
 11068	            surface = surface.child(menu);
 11069	        }
 11070	        surface
 11071	    }
 11072
 11073	    fn cycle_locale(&mut self, cx: &mut Context<Self>) {
 11074	        let current = cx.global::<Catalog>().locale();
 11075	        let index = Locale::ALL.iter().position(|l| *l == current).unwrap_or(0);
 11076	        let next = Locale::ALL[(index + 1) % Locale::ALL.len()];
 11077	        cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(next));
 11078	        let lifecycle = self.notification_client.lifecycle.clone();
 11079	        cx.spawn(async move |_, _| locale_changed(&lifecycle, next.code()).await)
 11080	            .detach();
 11081	        self.persist_setting("locale", "preference", json!(next.code()));
 11082	        cx.notify();
 11083	    }
 11084
 11085	    fn settings_rows(&self, cx: &App) -> Rc<Vec<SettingsSectionRow>> {
 11086	        let locale = cx.global::<Catalog>().locale();
 11087	        let rows = self.settings_sections.rows(locale);
 11088	        if !self.remote_connection_available
 11089	            || rows
 11090	                .iter()
 11091	                .any(|row| row.id.as_str() == "remote-connection")
 11092	        {
 11093	            return rows;
 11094	        }
 11095	        let mut combined = rows.as_ref().clone();
 11096	        combined.push(SettingsSectionRow {
 11097	            id: "remote-connection".into(),
 11098	            order: 25,
 11099	            label: remote_connection::remote_connection_copy(locale.code(), "title").into(),
 11100	        });
 11101	        combined.sort_by_key(|row| row.order);
 11102	        Rc::new(combined)
 11103	    }
 11104
 11105	    fn drain_remote_connection_clipboard(&mut self, cx: &mut Context<Self>) {
 11106	        while let Ok((text, done)) = self.remote_connection_clipboard_receiver.try_recv() {
 11107	            cx.write_to_clipboard(ClipboardItem::new_string(text));
 11108	            let _ = done.send(true);
 11109	        }
 11110	    }
 11111
 11112	    fn ensure_remote_connection_probe(&mut self, cx: &mut Context<Self>) {
 11113	        self.drain_remote_connection_clipboard(cx);
 11114	        if self.remote_connection_available || self.remote_connection_probe_started {
 11115	            return;
 11116	        }
 11117	        self.remote_connection_probe_started = true;
 11118	        let bridge = self.host_bridge.clone();
 11119	        cx.spawn(async move |entity, cx| {
 11120	            let result = remote_connection_call_raw(
 11121	                &bridge,
```

The only split control mutates state (`terminal_sidebar.split`) and is disabled visually once `secondary.is_some()`; no secondary element, floating element, divider, drag/drop target, drop scrim, More tools popover, or strip overflow mask is rendered.

## Oracle contract excerpts
`packages/client/ui-dockkit/src/components/dockkit.module.css`: strip 38px/28px, chips 80..170px, 24px strip masks, 10px insertion slots, 2px caret, 0.5px divider with 8px hit target, scrim `bg-base` 72% + 6px blur, zone cards 40% edge / 50% horizontal with 8px padding, floating panels fixed at 60 with 20px resize grip.
`packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx`: chrome rides the top-right pane strip; intents include focusTab/focusPane/splitPane/addTab/closeTab/duplicateTab/floatTab/unfloatPane/placeTab/dropTab/moveFloat/resizeFloat/resizeSplit.
