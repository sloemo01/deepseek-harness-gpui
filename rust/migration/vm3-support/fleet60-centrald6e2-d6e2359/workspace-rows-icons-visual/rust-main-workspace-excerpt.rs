rust/apps/dsh-gpui/src/main.rs exact candidate excerpts
--- project_browser_snapshot access/status baseline lines 2147-2235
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
--- sync_workspace_sessions status projection lines 11115-11142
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
